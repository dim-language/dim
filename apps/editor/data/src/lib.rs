//! The editor's data: the open project (`project.rs`), read and written through storage requests the host
//! runs, and the compiler and map (`view.rs`) over it. `app.contract` asks for all of it.
//!
//! Reading or writing is a job: a queue of steps, one storage request each, kept per source between
//! `answer` and the `parse` calls that bring each step's reply.

mod inspect;
mod project;
mod view;

use std::collections::{HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use dim::load::MemLoader;
use dim_map::Tree;

use exact_runner::{Answer, DataError, DataSource, Outcome, Request, Store, Value};
use serde_json::{json, Value as Json};

pub use project::{Conflict, Kind, Project, Stat, LOCAL_ROOT};

#[allow(dead_code, clippy::all)]
mod shapes {
    include!(concat!(env!("OUT_DIR"), "/shapes.rs"));
}
use shapes::{
    Caret, Child, Compiled, ContractValue, Crumb, Diag, EdgeInfo, Element, FileText, Flow, FlowInfo, FlowRef,
    Highlight, KindRule, Link, Loaded, MapBox, MapEdge, MapRect, NameCheck, Outline, Place, ProjectFile, ProjectView,
    Relation, Reply, Span, StepRow, TreeRow,
};

/// What the editor may reach: the folders and files the person chose, kept to reopen after a relaunch, and
/// the local project in the app's storage.
const GRANTS: &str = "fs.read doc:/\nfs.write doc:/\nfs.read app:/data\nfs.write app:/data\ndoc.keep";

/// The topic a host announces when a watched document changes (`exact_data::documents::watch_topic`).
fn watch_topic(path: &str) -> String {
    format!("doc-watch:{path}")
}

fn storage(op: &str, args: Json) -> Request {
    let body = serde_json::to_vec(&json!({ "version": 1, "op": op, "args": args })).unwrap();
    Request::storage(body)
}

fn storage_reply(outcome: Outcome) -> Result<Json, String> {
    match outcome {
        Outcome::Storage(bytes) => {
            let value: Json = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
            match value.get("error").and_then(Json::as_str) {
                Some(error) => Err(error.to_string()),
                None => Ok(value),
            }
        }
        Outcome::Failed { message, .. } => Err(message),
        _ => Err("balasan storage tidak dikenal".to_string()),
    }
}

fn stat_of(v: &Json) -> Option<Stat> {
    Some(Stat {
        modified: v["modifiedMs"].as_f64()?,
        size: v["size"].as_u64()?,
    })
}

fn text_of(v: &Json) -> Result<String, String> {
    let bytes = v["base64"]
        .as_str()
        .and_then(exact_runner::agent::unbase64)
        .ok_or("isi file tidak terbaca")?;
    String::from_utf8(bytes).map_err(|_| "bukan teks UTF-8".to_string())
}

/// Whether a storage error says the path is not there. Hosts say it as a code (`ENOENT`) or in words
/// ("no such file or directory" on the web, "No such file or directory (os error 2)" on macOS).
fn missing(error: &str) -> bool {
    error.contains("ENOENT") || error.to_ascii_lowercase().contains("no such file")
}

/// A storage error as a person reads it.
fn plain(error: &str) -> String {
    if missing(error) {
        "tidak ditemukan".to_string()
    } else if error.contains("EACCES") {
        "izin aksesnya belum diberikan lagi".to_string()
    } else if error.contains("ECHANGED") {
        "berubah di disk sejak dibaca".to_string()
    } else {
        error.to_string()
    }
}

#[derive(Debug)]
enum Step {
    /// Is the chosen document a folder or a file?
    StatRoot,
    /// The local project's folder does not exist yet: make it, then write the example into it.
    MakeRoot,
    Seed(String),
    ReadDir,
    /// `true`: read it even if its stat has not changed (after a refused write).
    StatFile(String, bool),
    ReadFile(String, Option<Stat>),
    Write(String, String),
    StatWritten(String, String),
    Remove(String),
}

#[derive(Default)]
struct Job {
    steps: VecDeque<Step>,
    current: Option<Step>,
    /// A load of another root builds its project here, and only replaces the open one once it is read.
    incoming: Option<Project>,
    problems: Vec<String>,
    /// The reply's message when nothing went wrong.
    done: String,
}

impl Job {
    fn new(steps: impl IntoIterator<Item = Step>) -> Job {
        Job {
            steps: steps.into_iter().collect(),
            ..Job::default()
        }
    }
}

/// The editor's data source.
pub struct DimEditor {
    project: Project,
    /// Whether `project` was read from storage (the first frame shows the example before it is).
    loaded: bool,
    /// Goes up whenever the project changes other than by typing; the view and the map follow it.
    rev: u64,
    jobs: HashMap<String, Job>,
    /// The last text that compiled (its file and text), laid out again while the text has errors.
    good: Option<(String, String)>,
    /// What was open at the last ask, for the zoom's hysteresis.
    open: HashSet<String>,
    /// The last compile the side panels asked for, by a hash of the texts it read.
    model: Option<(u64, Arc<dim::Output>)>,
    /// The last texts that compiled (every file of the project) and their model: what an edit on the map is
    /// planned from, since the model's positions point into them (`dim_edit`).
    valid: Option<(HashMap<String, String>, Arc<dim::Output>)>,
}

impl Default for DimEditor {
    fn default() -> Self {
        DimEditor {
            project: Project::example(),
            loaded: false,
            rev: 0,
            jobs: HashMap::new(),
            good: None,
            open: HashSet::new(),
            model: None,
            valid: None,
        }
    }
}

fn arg<'a>(source: &str, args: &'a [Value], i: usize) -> Result<&'a str, DataError> {
    args.get(i)
        .and_then(Value::as_str)
        .ok_or_else(|| DataError::BadArguments(source.into()))
}

fn number(source: &str, args: &[Value], i: usize) -> Result<f64, DataError> {
    match args.get(i) {
        Some(Value::Number(n)) => Ok(*n),
        _ => Err(DataError::BadArguments(source.into())),
    }
}

fn flag(source: &str, args: &[Value], i: usize) -> Result<bool, DataError> {
    match args.get(i) {
        Some(Value::Bool(b)) => Ok(*b),
        _ => Err(DataError::BadArguments(source.into())),
    }
}

fn reply(ok: bool, message: &str) -> Value {
    Reply {
        ok,
        message: message.to_string(),
    }
    .to_value()
}

impl DimEditor {
    fn loaded_value(&self) -> Value {
        Loaded {
            root: self.project.root.clone(),
            kind: self.project.kind.name().to_string(),
            rev: self.rev as f64,
            message: self.project.message.clone(),
        }
        .to_value()
    }

    fn view_value(&self) -> Value {
        let p = &self.project;
        let used = view::used_files(&p.entry, &p.texts());
        ProjectView {
            root: p.root.clone(),
            name: p.name(),
            kind: p.kind.name().to_string(),
            entry: p.entry.clone(),
            unsaved: p.unsaved(),
            message: p.message.clone(),
            undo: match p.notice {
                true => p.undo_label().unwrap_or_default().to_string(),
                false => String::new(),
            },
            undo_label: p.undo_label().unwrap_or_default().to_string(),
            redo_label: p.redo_label().unwrap_or_default().to_string(),
            rev: self.rev as f64,
            files: p
                .files
                .iter()
                .map(|(name, f)| ProjectFile {
                    name: name.clone(),
                    dirty: p.kind != Kind::Local && f.dirty(),
                    used: used.contains(name),
                    conflict: match f.conflict {
                        Some(Conflict::Changed(_)) => "changed",
                        Some(Conflict::Gone) => "gone",
                        None => "",
                    }
                    .to_string(),
                })
                .collect(),
        }
        .to_value()
    }

    /// The project's texts with `text` typed over `file`, as the compiler reads them.
    fn texts_with(&self, file: &str, text: &str) -> HashMap<String, String> {
        let mut texts = self.project.texts();
        if texts.contains_key(file) {
            texts.insert(file.to_string(), text.to_string());
        }
        texts
    }

    /// The model the side panels describe: the project compiled with `text` over `file`, else, while that
    /// has errors, with the last text that compiled, as the map does. `None` without files.
    fn model_for(&mut self, file: &str, text: &str) -> Option<Arc<dim::Output>> {
        if self.project.files.is_empty() {
            return None;
        }
        let entry = self.project.entry.clone();
        let mut texts = self.texts_with(file, text);
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        entry.hash(&mut hasher);
        let mut names: Vec<&String> = texts.keys().collect();
        names.sort();
        for n in names {
            (n, &texts[n]).hash(&mut hasher);
        }
        let key = hasher.finish();
        if let Some((k, out)) = &self.model {
            if *k == key {
                return Some(out.clone());
            }
        }
        let compile = |texts: &HashMap<String, String>| {
            let entry_text = texts.get(&entry).cloned().unwrap_or_default();
            dim::compile_with(&entry, &entry_text, &MemLoader { files: texts.clone() })
        };
        let mut out = compile(&texts);
        if out.model.is_none() {
            if let Some((gf, gt)) = &self.good {
                if texts.contains_key(gf) {
                    texts.insert(gf.clone(), gt.clone());
                    out = compile(&texts);
                }
            }
        }
        let out = Arc::new(out);
        self.model = Some((key, out.clone()));
        if out.model.is_some() {
            self.valid = Some((texts, out.clone()));
        }
        Some(out)
    }

    /// Another project or entry: what compiled before says nothing about it.
    fn forget_compiles(&mut self) {
        self.good = None;
        self.model = None;
        self.valid = None;
    }

    /// Plan an edit on the map and make it, as typing: planned from the last texts that compiled, checked by
    /// the compiler, then carried over to the texts as they are now (which may have errors). Returns the
    /// edit's label and the element to show afterwards.
    fn edit_map(&mut self, op: &str, a: &str, b: &str, c: &str) -> Result<(String, String), String> {
        // Compile what is there now: when it compiles, it is what the edit starts from.
        let entry = self.project.entry.clone();
        let entry_text = self
            .project
            .files
            .get(&entry)
            .map(|f| f.text.clone())
            .unwrap_or_default();
        self.model_for(&entry, &entry_text);
        let (valid, out) = self.valid.clone().ok_or("Belum ada peta untuk diedit.")?;
        let model = out.model.as_ref().ok_or("Belum ada peta untuk diedit.")?;
        let base = dim_edit::Base {
            entry: &entry,
            valid: &valid,
            model,
        };
        let plan = match op {
            "add" => base.add_element((!a.is_empty()).then_some(a), b, c)?,
            "rename" => base.rename_element(a, b)?,
            "move" => base.move_element(a, b)?,
            "delete" => base.delete_element(a)?,
            "relate" => base.add_relation(a, b, c)?,
            "relabel" => base.relabel_relation(a, b)?,
            "unrelate" => base.delete_relation(a)?,
            _ => return Err(format!("Edit {op} tidak dikenal.")),
        };
        let focus = plan.focus.clone().unwrap_or_default();
        if plan.files.is_empty() {
            return Ok((String::new(), focus));
        }
        let changes = dim_edit::carry(&plan.what, &valid, &self.project.texts(), plan.files)?;
        self.project.rewrite(&plan.label, changes);
        Ok((plan.label, focus))
    }

    fn compiled(&mut self, file: &str, text: &str, zoom: f32, flow: &str) -> Value {
        if self.project.files.is_empty() {
            return to_shape(&view::Compiled::empty(), &[], true).to_value();
        }
        let mut texts = self.texts_with(file, text);
        let p = &self.project;
        let fresh = view::compile(&p.entry, &texts, zoom, flow, &self.open);
        if fresh.ok {
            self.open = fresh.open.clone();
            self.good = Some((file.to_string(), text.to_string()));
            return to_shape(&fresh, &fresh.diags, true).to_value();
        }
        match &self.good {
            Some((gf, gt)) if texts.contains_key(gf) => {
                texts.insert(gf.clone(), gt.clone());
                let shown = view::compile(&p.entry, &texts, zoom, flow, &self.open);
                self.open = shown.open.clone();
                to_shape(&shown, &fresh.diags, false).to_value()
            }
            _ => to_shape(&fresh, &fresh.diags, false).to_value(),
        }
    }

    /// Start a load of `root`: a new one, or the open one read again after a change on disk.
    fn start_load(&mut self, store: &mut Store, root: &str) -> Answer {
        let root = if root.is_empty() { LOCAL_ROOT } else { root };
        let fresh = !self.loaded || root != self.project.root;
        if !fresh {
            if self.project.kind == Kind::Local {
                // Only this app writes the local project: nothing to read again.
                return Answer::Now(self.loaded_value());
            }
            self.watch(store);
            let first = match self.project.kind {
                Kind::Single => Step::StatFile(self.project.entry.clone(), false),
                _ => Step::ReadDir,
            };
            return self.run("load", Job::new([first]));
        }
        let kind = if root.starts_with("doc:/") {
            store.observe_topic(&watch_topic(root));
            Kind::Folder
        } else {
            Kind::Local
        };
        let mut job = Job::new([if kind == Kind::Local {
            Step::ReadDir
        } else {
            Step::StatRoot
        }]);
        job.incoming = Some(Project::empty(root, kind));
        self.run("load", job)
    }

    /// Ask to hear about changes to the open folder and its files.
    fn watch(&self, store: &mut Store) {
        let p = &self.project;
        if p.kind == Kind::Local {
            return;
        }
        store.observe_topic(&watch_topic(&p.root));
        if p.kind == Kind::Folder {
            for name in p.files.keys() {
                store.observe_topic(&watch_topic(&p.path(name)));
            }
        }
    }

    /// Write every file with edits, then remove `gone`, as a job for `source`; `done` is the reply's message.
    fn sync(&mut self, source: &str, gone: Vec<String>, done: &str) -> Answer {
        self.rev += 1;
        let p = &self.project;
        let mut job = Job::new(
            p.files
                .iter()
                .filter(|(_, f)| f.dirty() && f.conflict.is_none())
                .map(|(n, f)| Step::Write(n.clone(), f.text.clone()))
                .chain(gone.into_iter().map(Step::Remove)),
        );
        job.problems = p
            .files
            .iter()
            .filter(|(_, f)| f.conflict.is_some())
            .map(|(n, _)| format!("{n} belum disimpan karena berbeda dengan versi di disk."))
            .collect();
        job.done = done.to_string();
        self.run(source, job)
    }

    /// The project a job's paths are in: the one it is loading, or the open one.
    fn target<'a>(&'a mut self, job: &'a mut Job) -> &'a mut Project {
        match job.incoming.as_mut() {
            Some(p) => p,
            None => &mut self.project,
        }
    }

    /// Send the job's next step, or finish it.
    fn run(&mut self, source: &str, mut job: Job) -> Answer {
        let Some(step) = job.steps.pop_front() else {
            return Answer::Now(self.finish(source, job));
        };
        let p = self.target(&mut job);
        let request = match &step {
            Step::StatRoot => storage("fs.stat", json!({ "path": p.root })),
            Step::MakeRoot => storage("fs.mkdir", json!({ "path": p.root })),
            Step::Seed(name) => {
                let text = project::EXAMPLE
                    .iter()
                    .find(|(n, _)| n == name)
                    .map(|(_, t)| *t)
                    .unwrap_or("");
                storage("fs.atomicWriteFile", json!({ "path": p.path(name), "text": text }))
            }
            Step::ReadDir => storage("fs.readdir", json!({ "path": p.root })),
            Step::StatFile(name, _) | Step::StatWritten(name, _) => storage("fs.stat", json!({ "path": p.path(name) })),
            Step::ReadFile(name, _) => storage("fs.readFile", json!({ "path": p.path(name) })),
            Step::Write(name, text) => {
                let expect = match (p.kind, p.files.get(name).and_then(|f| f.stat)) {
                    (Kind::Local, _) | (_, None) => Json::Null,
                    (_, Some(s)) => json!({ "modifiedMs": s.modified, "size": s.size }),
                };
                storage(
                    "fs.atomicWriteFile",
                    json!({ "path": p.path(name), "text": text, "expect": expect }),
                )
            }
            Step::Remove(name) => storage("fs.rm", json!({ "path": p.path(name) })),
        };
        job.current = Some(step);
        self.jobs.insert(source.to_string(), job);
        Answer::Later(request)
    }

    /// A step's reply: change the project, queue what follows, and run the next step.
    fn advance(&mut self, store: &mut Store, source: &str, outcome: Outcome) -> Answer {
        let Some(mut job) = self.jobs.remove(source) else {
            return Answer::Now(reply(false, "Balasan tanpa permintaan."));
        };
        let Some(step) = job.current.take() else {
            return self.run(source, job);
        };
        let result = storage_reply(outcome);
        match step {
            Step::StatRoot => match result {
                Ok(stat) if stat["isDirectory"] == Json::Bool(true) => job.steps.push_front(Step::ReadDir),
                Ok(stat) => {
                    let p = job.incoming.as_mut().unwrap();
                    p.kind = Kind::Single;
                    let name = project::name_of(&p.root);
                    p.entry = name.clone();
                    job.steps.push_front(Step::ReadFile(name, stat_of(&stat)));
                }
                Err(e) => self.fall_back(&mut job, &e),
            },
            Step::MakeRoot => match result {
                Ok(_) => job
                    .steps
                    .extend(project::EXAMPLE.iter().map(|(n, _)| Step::Seed(n.to_string()))),
                Err(e) => self.memory_only(&mut job, &e),
            },
            Step::Seed(name) => {
                if let Err(e) = result {
                    job.problems.push(format!("{name}: {}", plain(&e)));
                }
                let text = project::EXAMPLE
                    .iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, t)| *t)
                    .unwrap_or("");
                self.target(&mut job).read(&name, text.to_string(), None);
            }
            Step::ReadDir => match result {
                Ok(listing) => {
                    let mut names: Vec<String> = listing
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Json::as_str)
                        .filter(|n| n.ends_with(".dim"))
                        .map(str::to_string)
                        .collect();
                    names.sort();
                    let fresh = job.incoming.is_some();
                    let p = self.target(&mut job);
                    let local = p.kind == Kind::Local;
                    if !fresh {
                        p.listed(&names);
                    }
                    for name in &names {
                        if !local {
                            store.observe_topic(&watch_topic(&p.path(name)));
                        }
                    }
                    job.steps.extend(names.into_iter().map(|n| {
                        if local {
                            Step::ReadFile(n, None)
                        } else {
                            Step::StatFile(n, false)
                        }
                    }));
                }
                Err(e) => match job.incoming.as_ref().map(|p| p.kind) {
                    Some(Kind::Local) if missing(&e) => job.steps.push_front(Step::MakeRoot),
                    Some(Kind::Local) => self.memory_only(&mut job, &e),
                    Some(_) => self.fall_back(&mut job, &e),
                    None => job.problems.push(format!("Folder tidak terbaca: {}.", plain(&e))),
                },
            },
            Step::StatFile(name, force) => {
                if let Ok(stat) = result {
                    let stat = stat_of(&stat);
                    let known = self.target(&mut job).files.get(&name).and_then(|f| f.stat);
                    if force || known.is_none() || known != stat {
                        job.steps.push_front(Step::ReadFile(name, stat));
                    }
                }
            }
            Step::ReadFile(name, stat) => match result.and_then(|v| text_of(&v)) {
                Ok(text) => self.target(&mut job).read(&name, text, stat),
                Err(e) => job.problems.push(format!("{name} tidak terbaca: {}.", plain(&e))),
            },
            Step::Write(name, text) => match result {
                Ok(_) if self.project.kind == Kind::Local => self.project.wrote(&name, &text, None),
                Ok(_) => job.steps.push_front(Step::StatWritten(name, text)),
                Err(e) if e.contains("ECHANGED") => {
                    job.problems
                        .push(format!("{name} belum disimpan: berubah di disk sejak dibaca."));
                    job.steps.push_front(Step::StatFile(name, true));
                }
                Err(e) => job.problems.push(format!("{name} belum disimpan: {}.", plain(&e))),
            },
            Step::StatWritten(name, text) => {
                let stat = result.ok().and_then(|v| stat_of(&v));
                self.project.wrote(&name, &text, stat);
            }
            Step::Remove(name) => {
                if let Err(e) = result {
                    if !missing(&e) {
                        job.problems.push(format!("{name} tidak terhapus: {}.", plain(&e)));
                    }
                }
            }
        }
        self.run(source, job)
    }

    /// A chosen folder or file that cannot be read: open the local project instead, and say why.
    fn fall_back(&mut self, job: &mut Job, error: &str) {
        let name = job
            .incoming
            .as_ref()
            .map(|p| project::name_of(&p.root))
            .unwrap_or_default();
        let mut p = Project::empty(LOCAL_ROOT, Kind::Local);
        p.message = format!(
            "{name} tidak bisa dibuka ({}), jadi proyek lokal yang dibuka.",
            plain(error)
        );
        job.incoming = Some(p);
        job.steps = VecDeque::from([Step::ReadDir]);
    }

    /// No app storage (a drive with no scratch store): the example, kept in memory only.
    fn memory_only(&mut self, job: &mut Job, error: &str) {
        let mut p = Project::example();
        p.message = format!(
            "Penyimpanan app tidak tersedia ({}), jadi perubahan tidak disimpan.",
            plain(error)
        );
        job.incoming = Some(p);
        job.steps.clear();
    }

    fn finish(&mut self, source: &str, job: Job) -> Value {
        if source == "load" {
            if let Some(p) = job.incoming {
                self.project = p;
                self.loaded = true;
                self.forget_compiles();
                self.open.clear();
            }
            self.project.settle_entry();
            self.rev += 1;
            return self.loaded_value();
        }
        self.rev += 1;
        let ok = job.problems.is_empty();
        reply(ok, &if ok { job.done } else { job.problems.join(" ") })
    }

    /// The mutations: each changes the project in memory, then writes what it must.
    fn mutate(&mut self, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        let kind = self.project.kind;
        let local = kind == Kind::Local;
        Ok(match source {
            "putText" => {
                let (name, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                if !self.project.put_text(name, text) {
                    return Ok(Answer::Now(reply(false, "File itu sudah tidak ada.")));
                }
                if local {
                    let path = self.project.path(name);
                    Answer::Later(storage("fs.atomicWriteFile", json!({ "path": path, "text": text })))
                } else {
                    Answer::Now(reply(true, ""))
                }
            }
            "saveAll" => self.sync(source, vec![], "Tersimpan."),
            "addFile" => {
                if kind == Kind::Single {
                    return Ok(Answer::Now(reply(false, "Buka foldernya dulu untuk menambah file.")));
                }
                let name = self.project.add_file();
                if local {
                    self.sync(source, vec![], &name)
                } else {
                    self.rev += 1;
                    Answer::Now(reply(true, &name))
                }
            }
            "renameFile" => {
                let (old, raw) = (arg(source, args, 0)?, arg(source, args, 1)?);
                if kind == Kind::Single {
                    return Ok(Answer::Now(reply(
                        false,
                        "Buka foldernya dulu untuk mengganti nama file.",
                    )));
                }
                let new = match self.project.check_name(raw, old) {
                    Ok(new) => new,
                    Err(e) => return Ok(Answer::Now(reply(false, &e))),
                };
                if new == old || !self.project.files.contains_key(old) {
                    return Ok(Answer::Now(reply(true, "")));
                }
                let on_disk = self.project.files[old].disk.is_some();
                self.project.rename(old, &new);
                self.sync(source, if on_disk { vec![old.to_string()] } else { vec![] }, "")
            }
            "deleteFile" => {
                let name = arg(source, args, 0)?;
                if name == self.project.entry {
                    return Ok(Answer::Now(reply(false, "File utama tidak bisa dihapus.")));
                }
                let on_disk = self.project.files.get(name).is_some_and(|f| f.disk.is_some());
                self.project.remove(name);
                self.sync(source, if on_disk { vec![name.to_string()] } else { vec![] }, "")
            }
            "undoLast" | "redoLast" => {
                let restored = match source {
                    "undoLast" => self.project.undo(),
                    _ => self.project.redo(),
                };
                match restored {
                    // A rename or delete reached the disk, so its undo does too; a local project writes everything.
                    Ok(r) if r.disk || local => self.sync(source, r.gone, ""),
                    Ok(_) => {
                        self.rev += 1;
                        Answer::Now(reply(true, ""))
                    }
                    Err(e) => Answer::Now(reply(false, &e)),
                }
            }
            "forgetUndo" => {
                self.project.notice = false;
                self.rev += 1;
                Answer::Now(reply(true, ""))
            }
            // An edit on the map: `op` and up to three arguments. The reply's message is the element to show.
            "editMap" => {
                let op = arg(source, args, 0)?;
                let (a, b, c) = (arg(source, args, 1)?, arg(source, args, 2)?, arg(source, args, 3)?);
                match self.edit_map(op, a, b, c) {
                    Ok((label, focus)) if !label.is_empty() && local => self.sync(source, vec![], &focus),
                    Ok((_, focus)) => {
                        self.rev += 1;
                        Answer::Now(reply(true, &focus))
                    }
                    Err(e) => Answer::Now(reply(false, &e)),
                }
            }
            "setEntry" => {
                let name = arg(source, args, 0)?;
                if self.project.files.contains_key(name) {
                    self.project.entry = name.to_string();
                    self.forget_compiles();
                }
                self.rev += 1;
                Answer::Now(reply(true, ""))
            }
            "resolveConflict" => {
                let (name, keep) = (arg(source, args, 0)?, flag(source, args, 1)?);
                self.project.resolve(name, keep);
                self.rev += 1;
                Answer::Now(reply(true, ""))
            }
            _ => return Err(DataError::UnknownSource(source.into())),
        })
    }
}

const MUTATIONS: [&str; 11] = [
    "putText",
    "saveAll",
    "addFile",
    "renameFile",
    "deleteFile",
    "undoLast",
    "redoLast",
    "forgetUndo",
    "editMap",
    "setEntry",
    "resolveConflict",
];

fn to_shape(c: &view::Compiled, diags: &[view::ViewDiag], ok: bool) -> Compiled {
    Compiled {
        ok,
        width: c.width,
        height: c.height,
        boxes: c
            .boxes
            .iter()
            .map(|b| MapBox {
                id: b.id.clone(),
                x: b.x,
                y: b.y,
                w: b.w,
                h: b.h,
                kind: b.kind.to_string(),
                name: b.name.clone(),
                kind_label: b.kind_label.clone(),
                detail: b.detail.clone(),
                icon: b.icon.to_string(),
                node: b.node.to_string(),
                depth: b.depth,
                file: b.file.clone(),
                start: b.start,
                end: b.end,
                line: b.line,
                description: b.description.clone(),
                summary: b.summary.clone(),
            })
            .collect(),
        edges: c
            .edges
            .iter()
            .map(|e| MapEdge {
                id: e.id.clone(),
                from: e.from.clone(),
                to: e.to.clone(),
                from_name: e.from_name.clone(),
                to_name: e.to_name.clone(),
                sources: e.sources.clone(),
                d: e.d.clone(),
                head: e.head.clone(),
                in_flow: e.in_flow,
                structural: e.structural,
                label: e.label.clone(),
                step: e.step.clone(),
                lx: e.lx,
                ly: e.ly,
            })
            .collect(),
        diags: diags
            .iter()
            .map(|d| Diag {
                severity: d.severity.to_string(),
                code: d.code.clone(),
                message: d.message.clone(),
                file: d.file.clone(),
                line: d.line,
                col: d.col,
                start: d.start,
                end: d.end,
            })
            .collect(),
        flows: c
            .flows
            .iter()
            .map(|f| Flow {
                id: f.id.clone(),
                name: f.name.clone(),
                steps: f.steps,
            })
            .collect(),
        rects: c
            .rects
            .iter()
            .map(|r| MapRect {
                id: r.id.clone(),
                x: r.x,
                y: r.y,
                w: r.w,
                h: r.h,
            })
            .collect(),
        level_label: c.level_label.clone(),
    }
}

/// What each kind may hold ("" for the top level), from the language's nesting rules, for the "Tambah isi…"
/// menu and sheet.
fn kind_rules() -> Vec<KindRule> {
    std::iter::once(None)
        .chain(dim::ast::KINDS.into_iter().map(|k| Some(k.as_str())))
        .map(|parent| KindRule {
            parent: parent.unwrap_or("").to_string(),
            kinds: dim_edit::child_kinds(parent).into_iter().map(str::to_string).collect(),
        })
        .collect()
}

fn place(p: &inspect::Place) -> Place {
    Place {
        file: p.file.clone(),
        line: p.line,
        start: p.start,
        end: p.end,
    }
}

fn no_place() -> Place {
    place(&inspect::Place::default())
}

fn outline_value(out: Option<&dim::Output>, toggled: &str, query: &str) -> Value {
    let rows = match out.and_then(|o| o.model.as_ref()) {
        Some(model) => {
            let tree = Tree::new(model);
            let toggled: HashSet<String> = toggled.lines().filter(|l| !l.is_empty()).map(String::from).collect();
            inspect::outline(&tree, &toggled, query)
                .into_iter()
                .map(|r| TreeRow {
                    id: r.id,
                    name: r.name,
                    depth: r.depth,
                    icon: r.icon.to_string(),
                    kind_label: r.kind_label,
                    branch: r.branch,
                    open: r.open,
                    external: r.external,
                })
                .collect()
        }
        None => vec![],
    };
    Outline { rows }.to_value()
}

fn element_value(out: Option<&dim::Output>, id: &str) -> Value {
    let found = out.and_then(|o| {
        let tree = Tree::new(o.model.as_ref()?);
        inspect::element(o, &tree, id)
    });
    match found {
        Some(e) => Element {
            id: e.id,
            name: e.name,
            icon: e.icon.to_string(),
            node: e.node.to_string(),
            inside: e.inside,
            touching: e.touching,
            kind_label: e.kind_label,
            tech: e.tech,
            description: e.description,
            place: place(&e.place),
            trail: e.trail.into_iter().map(|c| Crumb { id: c.id, name: c.name }).collect(),
            children: e
                .children
                .into_iter()
                .map(|c| Child {
                    id: c.id,
                    name: c.name,
                    icon: c.icon.to_string(),
                    summary: c.summary,
                })
                .collect(),
            links: e
                .links
                .into_iter()
                .map(|l| Link {
                    id: l.id,
                    name: l.name,
                    label: l.label,
                    incoming: l.incoming,
                })
                .collect(),
            flows: e
                .flows
                .into_iter()
                .map(|f| FlowRef {
                    id: f.id,
                    name: f.name,
                    steps: f.steps,
                })
                .collect(),
        },
        None => Element {
            id: String::new(),
            name: String::new(),
            icon: String::new(),
            node: String::new(),
            inside: 0.0,
            touching: 0.0,
            kind_label: String::new(),
            tech: String::new(),
            description: String::new(),
            place: no_place(),
            trail: vec![],
            children: vec![],
            links: vec![],
            flows: vec![],
        },
    }
    .to_value()
}

fn flow_value(out: Option<&dim::Output>, id: &str) -> Value {
    let found = out.and_then(|o| {
        let tree = Tree::new(o.model.as_ref()?);
        inspect::flow(o, &tree, id)
    });
    match found {
        Some(f) => FlowInfo {
            id: f.id,
            name: f.name,
            description: f.description,
            place: place(&f.place),
            steps: f
                .steps
                .into_iter()
                .map(|s| StepRow {
                    n: s.n,
                    label: s.label,
                    route: s.route,
                })
                .collect(),
        },
        None => FlowInfo {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            place: no_place(),
            steps: vec![],
        },
    }
    .to_value()
}

fn edge_value(out: Option<&dim::Output>, sources: &str) -> Value {
    let ids: Vec<&str> = sources.lines().filter(|l| !l.is_empty()).collect();
    let relations = out
        .and_then(|o| {
            let tree = Tree::new(o.model.as_ref()?);
            Some(inspect::relations(o, &tree, &ids))
        })
        .unwrap_or_default()
        .into_iter()
        .map(|r| Relation {
            id: r.id,
            from: r.from,
            to: r.to,
            label: r.label,
            op: r.op,
            tech: r.tech,
            place: place(&r.place),
        })
        .collect();
    EdgeInfo { relations }.to_value()
}

impl DataSource for DimEditor {
    fn grants(&self) -> &str {
        GRANTS
    }

    /// The pure sources: answered from memory, at build time for the first frame and at run time alike.
    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        match source {
            "load" => Ok(self.loaded_value()),
            "project" => Ok(self.view_value()),
            "fileText" => {
                let name = arg(source, args, 0)?;
                let (text, serial) = self
                    .project
                    .files
                    .get(name)
                    .map(|f| (f.text.clone(), f.serial as f64))
                    .unwrap_or_default();
                Ok(FileText {
                    name: name.to_string(),
                    text,
                    serial,
                }
                .to_value())
            }
            "freshName" => Ok(Value::str(&self.project.fresh_name())),
            "kindRules" => Ok(kind_rules().to_value()),
            "nameCheck" => {
                let (raw, current) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let (name, error) = match self.project.check_name(raw, current) {
                    Ok(name) => (name, String::new()),
                    Err(e) => (String::new(), e),
                };
                Ok(NameCheck { name, error }.to_value())
            }
            "compile" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let zoom = number(source, args, 2)? as f32;
                let flow = arg(source, args, 3)?;
                Ok(self.compiled(file, text, zoom, flow))
            }
            "outline" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let (toggled, query) = (arg(source, args, 2)?, arg(source, args, 3)?);
                let out = self.model_for(file, text);
                Ok(outline_value(out.as_deref(), toggled, query))
            }
            "element" => {
                let (id, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.model_for(file, text);
                Ok(element_value(out.as_deref(), id))
            }
            "flowInfo" => {
                let (id, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.model_for(file, text);
                Ok(flow_value(out.as_deref(), id))
            }
            "edgeInfo" => {
                let (sources, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.model_for(file, text);
                Ok(edge_value(out.as_deref(), sources))
            }
            "caret" => {
                let (text, start) = (arg(source, args, 0)?, number(source, args, 1)?);
                let c = view::caret(text, start);
                Ok(Caret {
                    line: c.line,
                    spans: c
                        .brackets
                        .into_iter()
                        .map(|s| Span {
                            name: s.name.to_string(),
                            start: s.start,
                            end: s.end,
                        })
                        .collect(),
                }
                .to_value())
            }
            "highlight" => {
                let text = arg(source, args, 0)?;
                let spans = view::highlight(text)
                    .into_iter()
                    .map(|s| Span {
                        name: s.name.to_string(),
                        start: s.start,
                        end: s.end,
                    })
                    .collect();
                let lines = text.split('\n');
                let cols = lines.clone().map(|l| l.encode_utf16().count()).max().unwrap_or(0) as f64;
                Ok(Highlight {
                    text: text.to_string(),
                    lines: lines.count() as f64,
                    cols,
                    spans,
                }
                .to_value())
            }
            s if MUTATIONS.contains(&s) => Err(DataError::Unavailable("storage is unavailable during bake".into())),
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }

    fn answer(&mut self, store: &mut Store, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        match source {
            "load" => Ok(self.start_load(store, arg(source, args, 0)?)),
            s if MUTATIONS.contains(&s) => self.mutate(source, args),
            _ => self.query(source, args).map(Answer::Now),
        }
    }

    fn parse(
        &mut self,
        store: &mut Store,
        source: &str,
        args: &[Value],
        outcome: Outcome,
    ) -> Result<Answer, DataError> {
        if source == "putText" {
            // The one write of a local project's edit; its arguments say what was written.
            let (name, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
            return Ok(Answer::Now(match storage_reply(outcome) {
                Ok(_) => {
                    self.project.wrote(name, text, None);
                    reply(true, "")
                }
                Err(e) => reply(false, &format!("{name} belum disimpan: {}.", plain(&e))),
            }));
        }
        Ok(self.advance(store, source, outcome))
    }
}

/// For tests: the project's texts as the compiler sees them.
#[doc(hidden)]
pub fn example_texts() -> HashMap<String, String> {
    Project::example().texts()
}

/// For tests: the map at `zoom` as (width, height, boxes, edges, level label, open set).
#[doc(hidden)]
pub fn view_for_tests(
    files: &HashMap<String, String>,
    zoom: f32,
    prev: &HashSet<String>,
) -> (f64, f64, usize, usize, String, HashSet<String>) {
    let c = view::compile("main.dim", files, zoom, "", prev);
    (c.width, c.height, c.boxes.len(), c.edges.len(), c.level_label, c.open)
}

/// For tests: every box of the everything-open layout as (id, w, h).
#[doc(hidden)]
pub fn view_rects_for_tests(files: &HashMap<String, String>) -> Vec<(String, f64, f64)> {
    let c = view::compile("main.dim", files, 16.0, "", &HashSet::new());
    c.boxes
        .iter()
        .filter(|b| b.kind != "member")
        .map(|b| (b.id.clone(), b.w, b.h))
        .collect()
}

/// For tests: the project as it is in memory.
#[doc(hidden)]
pub fn project_for_tests(source: &DimEditor) -> &Project {
    &source.project
}
