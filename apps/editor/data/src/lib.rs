//! The editor's data: the open project (`project.rs`), read and written through storage requests the host
//! runs, and the compiler and map (`view.rs`) over it. `app.contract` asks for all of it.
//!
//! Reading or writing is a job: a queue of steps, one storage request each, kept per source between
//! `answer` and the `parse` calls that bring each step's reply.

mod keyboard;
mod project;
mod view;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, OnceLock};

use dim::i18n::Lang;
use dim::i18n::Localized;
use dim::map::deployment::DeploymentMap;
use dim::map::{Tree, ZoomLayout, inspect};
use dim::model::{Op, SourceSpan};

use exact_runner::{Answer, DataError, DataSource, Outcome, Request, Store, Value};
use serde_json::{Value as Json, json};

pub use project::{Conflict, Kind, LOCAL_ROOT, Project, Stat};

#[allow(dead_code, clippy::all)]
mod shapes {
    include!(concat!(env!("OUT_DIR"), "/shapes.rs"));
}
use shapes::{
    Caret, Child, Compiled, ContractValue, Crumb, Diag, EdgeInfo, Element, FileText, Flow, FlowInfo, FlowRef,
    Highlight, KindRule, Link, Loaded, MapBox, MapEdge, MapRect, NameCheck, Outline, Place, ProjectFile, ProjectView,
    Relation, Reply, Span, StepRow, TreeRow,
};

const GRANTS: &str = "fs.read app:/data\nfs.write app:/data";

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
        _ => Err("UNEXPECTED_STORAGE_REPLY".to_string()),
    }
}

fn text_of(v: &Json) -> Result<String, Localized> {
    let bytes = v["base64"]
        .as_str()
        .and_then(exact_runner::agent::unbase64)
        .ok_or_else(|| Localized::new("could not read file contents", "isi file tidak terbaca"))?;
    String::from_utf8(bytes).map_err(|_| Localized::new("invalid UTF-8 text", "bukan teks UTF-8"))
}

/// Whether a storage error says the path is not there. Hosts say it as a code (`ENOENT`) or in words
/// ("no such file or directory" on the web, "No such file or directory (os error 2)" on macOS).
fn missing(error: &str) -> bool {
    error.contains("ENOENT") || error.to_ascii_lowercase().contains("no such file")
}

/// A storage error as a person reads it.
fn plain(error: &str) -> Localized {
    if missing(error) {
        Localized::new("not found", "tidak ditemukan")
    } else if error.contains("EACCES") {
        Localized::new("access denied", "akses ditolak")
    } else if error == "UNEXPECTED_STORAGE_REPLY" {
        Localized::new("unexpected storage reply", "balasan penyimpanan tidak dikenal")
    } else {
        Localized::new(error, error)
    }
}

fn save_error(name: &str, error: &str) -> Localized {
    let reason = plain(error);
    Localized::new(
        format!("Could not save {name}: {}.", reason.en),
        format!("{name} belum disimpan: {}.", reason.id),
    )
}

#[derive(Debug)]
enum Step {
    /// The local project's folder does not exist yet: make it, then write the example into it.
    MakeRoot,
    Seed(String),
    ReadDir,
    ReadFile(String),
    Write(String, String),
    Remove(String),
}

#[derive(Default)]
struct Job {
    steps: VecDeque<Step>,
    current: Option<Step>,
    /// A load of another root builds its project here, and only replaces the open one once it is read.
    incoming: Option<Project>,
    problems: Vec<Localized>,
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

struct ParsedProject {
    entry: String,
    texts: HashMap<String, String>,
    output: dim::Output,
    layout: Option<ZoomLayout>,
    deployments: HashMap<String, OnceLock<(DeploymentMap, ZoomLayout)>>,
}

/// The editor's data source.
pub struct DimEditor {
    project: Project,
    /// Whether `project` was read from storage (the first frame shows the example before it is).
    loaded: bool,
    /// Goes up whenever the project changes other than by typing; the view and the map follow it.
    rev: u64,
    jobs: HashMap<String, Job>,
    /// What was open at the last ask, for the zoom's hysteresis.
    open: HashSet<String>,
    /// The current parse provides diagnostics, even if the model has errors.
    parsed: Option<Arc<ParsedProject>>,
    /// The map, its side panels, and edits share the last valid model and its source positions.
    valid: Option<Arc<ParsedProject>>,
}

impl Default for DimEditor {
    fn default() -> Self {
        DimEditor {
            project: Project::example(),
            loaded: false,
            rev: 0,
            jobs: HashMap::new(),
            open: HashSet::new(),
            parsed: None,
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

fn reply(ok: bool, message: &str) -> Value {
    Reply {
        ok,
        message: message.to_string(),
        message_id: String::new(),
    }
    .to_value()
}

fn refusal(message: Localized) -> Value {
    Reply {
        ok: false,
        message: message.en,
        message_id: message.id,
    }
    .to_value()
}

impl DimEditor {
    fn loaded_value(&self) -> Value {
        Loaded { rev: self.rev as f64 }.to_value()
    }

    fn view_value(&self, language: &str) -> Value {
        let p = &self.project;
        let used = view::used_files(&p.entry, &p.texts());
        ProjectView {
            entry: p.entry.clone(),
            message: match (p.message.for_language(language), p.outdated()) {
                ("", true) => outdated_note().for_language(language).to_string(),
                (message, _) => message.to_string(),
            },
            outdated: p.outdated(),
            undo: match p.notice {
                true => p.undo_label(language).unwrap_or_default().to_string(),
                false => String::new(),
            },
            undo_label: p.undo_label(language).unwrap_or_default().to_string(),
            redo_label: p.redo_label(language).unwrap_or_default().to_string(),
            rev: self.rev as f64,
            files: p
                .files
                .keys()
                .map(|name| ProjectFile {
                    name: name.clone(),
                    used: used.contains(name),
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

    fn parse(&mut self, file: &str, text: &str) {
        if self.project.files.is_empty() {
            self.forget_compiles();
            return;
        }
        if self.parsed.as_ref().is_some_and(|p| p.entry != self.project.entry) {
            self.forget_compiles();
        }
        let entry = &self.project.entry;
        let texts = self.texts_with(file, text);
        if self
            .parsed
            .as_ref()
            .is_some_and(|p| &p.entry == entry && p.texts == texts)
        {
            return;
        }
        let output = view::parse(entry, &texts);
        let layout = output.model.as_ref().map(view::full_layout);
        let parsed = Arc::new(ParsedProject {
            entry: entry.clone(),
            texts,
            deployments: output
                .model
                .iter()
                .flat_map(|m| &m.environments)
                .map(|e| (e.id.clone(), OnceLock::new()))
                .collect(),
            output,
            layout,
        });
        if parsed.layout.is_some() {
            self.valid = Some(parsed.clone());
        }
        self.parsed = Some(parsed);
    }

    fn model_for(&mut self, file: &str, text: &str) -> Option<&dim::Output> {
        self.parse(file, text);
        self.valid.as_deref().or(self.parsed.as_deref()).map(|p| &p.output)
    }

    /// Another project or entry: what compiled before says nothing about it.
    fn forget_compiles(&mut self) {
        self.parsed = None;
        self.valid = None;
        self.open.clear();
    }

    /// Plan an edit on the map and make it, as typing: planned from the last texts that compiled, checked by
    /// the compiler, then carried over to the texts as they are now (which may have errors). Returns
    /// whether it changed any files and the element to show afterwards.
    fn edit_map(&mut self, op: &str, args: [&str; 4]) -> Result<(bool, String), Localized> {
        let [a, b, c, d] = args;
        // Compile what is there now: when it compiles, it is what the edit starts from.
        let entry = self.project.entry.clone();
        let entry_text = self
            .project
            .files
            .get(&entry)
            .map(|f| f.text.clone())
            .unwrap_or_default();
        self.parse(&entry, &entry_text);
        let no_map = || Localized::new("There is no map to edit yet.", "Belum ada peta untuk diedit.");
        let valid = self.valid.as_ref().ok_or_else(no_map)?;
        let model = valid.output.model.as_ref().ok_or_else(no_map)?;
        let base = dim::edit::Base {
            entry: &entry,
            valid: &valid.texts,
            model,
        };
        let plan = match op {
            "add" => base.add_element((!a.is_empty()).then_some(a), b, c),
            "rename" => base.rename_element(a, b),
            "move" => base.move_element(a, b),
            "delete" => base.delete_element(a),
            // From `a` to `b`, with the operation `c` (SPEC §9.3) and the label `d`.
            "relate" => {
                let op = Op::ALL.iter().copied().find(|o| o.as_str() == c).ok_or_else(|| {
                    Localized::new(
                        format!("Unknown operation: {c}."),
                        format!("Operasi {c} tidak dikenal."),
                    )
                })?;
                base.add_relation(a, b, op, d)
            }
            "relabel" => base.relabel_relation(a, b),
            "unrelate" => base.delete_relation(a),
            _ => {
                return Err(Localized::new(
                    format!("Unknown edit: {op}."),
                    format!("Edit {op} tidak dikenal."),
                ));
            }
        }?;
        let focus = plan.focus.clone().unwrap_or_default();
        if plan.files.is_empty() {
            return Ok((false, focus));
        }
        let changes = dim::edit::carry(&plan.what, &valid.texts, &self.project.texts(), plan.files)?;
        self.project.rewrite(plan.label, changes);
        Ok((true, focus))
    }

    fn compiled(&mut self, file: &str, text: &str, zoom: f32, flow: &str, language: &str, environment: &str) -> Value {
        self.parse(file, text);
        let Some(current) = self.parsed.as_deref() else {
            return to_shape(&view::Compiled::empty(), &[], true).to_value();
        };
        let shown = self
            .valid
            .as_deref()
            .and_then(|p| {
                let model = p.output.model.as_ref()?;
                let deployment = p.deployments.get(environment).map(|slot| {
                    slot.get_or_init(|| {
                        let map = DeploymentMap::new(model, environment).expect("compiled environment");
                        let layout = view::full_layout(&map.model);
                        (map, layout)
                    })
                });
                Some(view::render(
                    &p.output,
                    deployment.map_or(p.layout.as_ref()?, |(_, layout)| layout),
                    deployment.map(|(map, _)| map),
                    zoom,
                    flow,
                    &self.open,
                    language,
                ))
            })
            .unwrap_or_else(view::Compiled::empty);
        let mut result = to_shape(&shown, &view::diagnostics(&current.output), current.layout.is_some());
        if let Some(model) = self.valid.as_ref().and_then(|p| p.output.model.as_ref()) {
            result.environments = model
                .environments
                .iter()
                .map(|e| shapes::Environment {
                    id: e.id.clone(),
                    name: e.name.clone(),
                })
                .collect();
            if model.environment(environment).is_some() {
                result.environment = environment.into();
            }
        }
        self.open = shown.open;
        result.to_value()
    }

    fn start_load(&mut self) -> Answer {
        if self.loaded {
            return Answer::Now(self.loaded_value());
        }
        let mut job = Job::new([Step::ReadDir]);
        job.incoming = Some(Project::empty(LOCAL_ROOT, Kind::Local));
        self.run("load", job)
    }

    /// Write every file with edits, then remove `gone`, as a job for `source`; `done` is the reply's message.
    fn sync(&mut self, source: &str, gone: Vec<String>, done: &str) -> Answer {
        self.rev += 1;
        let p = &self.project;
        let mut job = Job::new(
            p.files
                .iter()
                .filter(|(_, f)| f.dirty())
                .map(|(n, f)| Step::Write(n.clone(), f.text.clone()))
                .chain(gone.into_iter().map(Step::Remove)),
        );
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
            Step::ReadFile(name) => storage("fs.readFile", json!({ "path": p.path(name) })),
            Step::Write(name, text) => storage("fs.atomicWriteFile", json!({ "path": p.path(name), "text": text })),
            Step::Remove(name) => storage("fs.rm", json!({ "path": p.path(name) })),
        };
        job.current = Some(step);
        self.jobs.insert(source.to_string(), job);
        Answer::Later(request)
    }

    /// A step's reply: change the project, queue what follows, and run the next step.
    fn advance(&mut self, source: &str, outcome: Outcome) -> Answer {
        let Some(mut job) = self.jobs.remove(source) else {
            return Answer::Now(refusal(Localized::new(
                "Unexpected storage reply.",
                "Balasan tanpa permintaan.",
            )));
        };
        let Some(step) = job.current.take() else {
            return self.run(source, job);
        };
        let result = storage_reply(outcome);
        match step {
            Step::MakeRoot => match result {
                Ok(_) => job
                    .steps
                    .extend(project::EXAMPLE.iter().map(|(n, _)| Step::Seed(n.to_string()))),
                Err(e) => self.memory_only(&mut job, &e),
            },
            Step::Seed(name) => {
                if let Err(e) = result {
                    job.problems.push(save_error(&name, &e));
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
                        .filter(|n| n.ends_with(".dim") || *n == dim::load::CONFIG_FILE)
                        .map(str::to_string)
                        .collect();
                    names.sort();
                    job.steps.extend(names.into_iter().map(Step::ReadFile));
                }
                Err(e) if missing(&e) => job.steps.push_front(Step::MakeRoot),
                Err(e) => self.memory_only(&mut job, &e),
            },
            Step::ReadFile(name) => match result.map_err(|e| plain(&e)).and_then(|v| text_of(&v)) {
                Ok(text) => self.target(&mut job).read(&name, text, None),
                Err(e) => job.problems.push(Localized::new(
                    format!("Could not read {name}: {}.", e.en),
                    format!("{name} tidak terbaca: {}.", e.id),
                )),
            },
            Step::Write(name, text) => match result {
                Ok(_) => self.project.wrote(&name, &text, None),
                Err(e) => job.problems.push(save_error(&name, &e)),
            },
            Step::Remove(name) => {
                if let Err(e) = result {
                    if !missing(&e) {
                        let reason = plain(&e);
                        job.problems.push(Localized::new(
                            format!("Could not delete {name}: {}.", reason.en),
                            format!("{name} tidak terhapus: {}.", reason.id),
                        ));
                    }
                }
            }
        }
        self.run(source, job)
    }

    /// No app storage (a drive with no scratch store): the example, kept in memory only.
    fn memory_only(&mut self, job: &mut Job, error: &str) {
        let mut p = Project::example();
        let reason = plain(error);
        p.message = Localized::new(
            format!(
                "App storage is unavailable ({}). Changes will be lost when you close the editor.",
                reason.en
            ),
            format!(
                "Penyimpanan aplikasi tidak tersedia ({}). Perubahan akan hilang saat editor ditutup.",
                reason.id
            ),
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
            }
            self.project.settle_entry();
            self.rev += 1;
            return self.loaded_value();
        }
        self.rev += 1;
        if job.problems.is_empty() {
            return reply(true, &job.done);
        }
        let join = |language| {
            job.problems
                .iter()
                .map(|p| p.for_language(language))
                .collect::<Vec<_>>()
                .join(" ")
        };
        refusal(Localized::new(join("en"), join("id")))
    }

    /// The mutations: each changes the project in memory, then writes what it must.
    fn mutate(&mut self, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        Ok(match source {
            "putText" => {
                let (name, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                if !self.project.put_text(name, text) {
                    return Ok(Answer::Now(refusal(Localized::new(
                        "This file no longer exists.",
                        "File itu sudah tidak ada.",
                    ))));
                }
                let path = self.project.path(name);
                Answer::Later(storage("fs.atomicWriteFile", json!({ "path": path, "text": text })))
            }
            "addFile" => {
                let name = self.project.add_file();
                self.sync(source, vec![], &name)
            }
            "loadExample" => {
                if self.project.kind != Kind::Local {
                    return Ok(Answer::Now(refusal(Localized::new(
                        "Only the local project can load the example.",
                        "Hanya proyek lokal yang bisa memuat contoh.",
                    ))));
                }
                let gone = self.project.load_example();
                self.forget_compiles();
                self.sync(source, gone, "")
            }
            "renameFile" => {
                let (old, raw) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let new = match self.project.check_name(raw, old) {
                    Ok(new) => new,
                    Err(e) => return Ok(Answer::Now(refusal(e))),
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
                    return Ok(Answer::Now(refusal(Localized::new(
                        "The main file cannot be deleted.",
                        "File utama tidak bisa dihapus.",
                    ))));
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
                    Ok(r) => self.sync(source, r.gone, ""),
                    Err(e) => Answer::Now(refusal(e)),
                }
            }
            "forgetUndo" => {
                self.project.notice = false;
                self.rev += 1;
                Answer::Now(reply(true, ""))
            }
            // An edit on the map: `op` and four arguments. The reply's message is the element to show.
            "editMap" => {
                let op = arg(source, args, 0)?;
                let rest = [
                    arg(source, args, 1)?,
                    arg(source, args, 2)?,
                    arg(source, args, 3)?,
                    arg(source, args, 4)?,
                ];
                match self.edit_map(op, rest) {
                    Ok((true, focus)) => self.sync(source, vec![], &focus),
                    Ok((_, focus)) => {
                        self.rev += 1;
                        Answer::Now(reply(true, &focus))
                    }
                    Err(e) => Answer::Now(refusal(e)),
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
            _ => return Err(DataError::UnknownSource(source.into())),
        })
    }
}

const MUTATIONS: [&str; 10] = [
    "putText",
    "addFile",
    "loadExample",
    "renameFile",
    "deleteFile",
    "undoLast",
    "redoLast",
    "forgetUndo",
    "editMap",
    "setEntry",
];

/// Why an outdated local project shows no map, and the way out.
fn outdated_note() -> Localized {
    let v = dim::model::VERSION;
    Localized::new(
        format!(
            "This project was saved by an earlier editor and has no dim.config, so dim {v} cannot read it. Load the dim {v} example to start again; your files are kept with names ending in .old.dim."
        ),
        format!(
            "Proyek ini disimpan oleh editor versi lama dan tidak punya dim.config, jadi dim {v} tidak bisa membacanya. Muat contoh dim {v} untuk mulai lagi; file-filemu tetap disimpan dengan nama berakhiran .old.dim."
        ),
    )
}

fn to_shape(c: &view::Compiled, diags: &[view::ViewDiag], ok: bool) -> Compiled {
    Compiled {
        ok,
        environment: String::new(),
        environments: vec![],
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
                mark: b.mark.to_string(),
                tone: b.tone.to_string(),
                external: b.external,
                node: b.node.to_string(),
                depth: b.depth,
                file: b.file.clone(),
                start: b.start,
                end: b.end,
                line: b.line,
                description: b.description.clone(),
                summary: b.summary.clone(),
                contents: b.contents.clone(),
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
                message_id: d.message_id.clone(),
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
                reveal_scale: r.reveal_scale,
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
        .chain(dim::ast::Kind::ALL.into_iter().map(|k| Some(k.as_str())))
        .map(|parent| KindRule {
            parent: parent.unwrap_or("").to_string(),
            kinds: dim::edit::child_kinds(parent).into_iter().map(str::to_string).collect(),
        })
        .collect()
}

/// Where the SDK says something is written, as the UTF-16 range the code field selects.
fn place(out: &dim::Output, span: Option<&SourceSpan>) -> Place {
    let Some(span) = span else { return no_place() };
    let text = out
        .files
        .iter()
        .find(|f| f.name == span.file)
        .map(|f| f.text.as_str())
        .unwrap_or("");
    Place {
        file: span.file.clone(),
        line: span.line as f64,
        start: view::utf16_line_col(text, span.line, span.col),
        end: view::utf16_line_col(text, span.end_line, span.end_col),
    }
}

fn no_place() -> Place {
    Place {
        file: String::new(),
        line: 0.0,
        start: 0.0,
        end: 0.0,
    }
}

fn crumbs(items: Vec<inspect::Crumb>) -> Vec<Crumb> {
    items.into_iter().map(|c| Crumb { id: c.id, name: c.name }).collect()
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
                    depth: r.depth as f64,
                    icon: view::kind_icon(r.kind).to_string(),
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

fn element_value(out: Option<&dim::Output>, id: &str, language: &str) -> Value {
    let found = out.and_then(|o| {
        let tree = Tree::new(o.model.as_ref()?);
        Some((o, inspect::element(&tree, id, Lang::parse(language))?))
    });
    match found {
        Some((o, e)) => Element {
            id: e.id,
            name: e.name,
            icon: view::kind_icon(e.node).to_string(),
            node: e.node.to_string(),
            inside: e.inside as f64,
            touching: e.touching as f64,
            kind_label: e.kind_label,
            tech: e.tech,
            description: e.description,
            place: place(o, e.place.as_ref()),
            source: e.source,
            types: crumbs(e.types),
            trail: crumbs(e.trail),
            children: e
                .children
                .into_iter()
                .map(|c| Child {
                    id: c.id,
                    name: c.name,
                    icon: view::kind_icon(c.kind).to_string(),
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
            source: String::new(),
            types: vec![],
            trail: vec![],
            children: vec![],
            links: vec![],
            flows: vec![],
        },
    }
    .to_value()
}

fn flow_value(out: Option<&dim::Output>, id: &str, language: &str) -> Value {
    let found = out.and_then(|o| {
        let tree = Tree::new(o.model.as_ref()?);
        Some((o, inspect::flow(&tree, id, Lang::parse(language))?))
    });
    match found {
        Some((o, f)) => FlowInfo {
            id: f.id,
            name: f.name,
            description: f.description,
            place: place(o, f.place.as_ref()),
            steps: f
                .steps
                .into_iter()
                .map(|s| StepRow {
                    number: s.number,
                    depth: s.depth as f64,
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

fn edge_value(out: Option<&dim::Output>, sources: &str, language: &str) -> Value {
    let ids: Vec<&str> = sources.lines().filter(|l| !l.is_empty()).collect();
    let Some((o, tree)) = out.and_then(|o| Some((o, Tree::new(o.model.as_ref()?)))) else {
        return EdgeInfo { relations: vec![] }.to_value();
    };
    let relations = inspect::relations(&tree, &ids, Lang::parse(language))
        .into_iter()
        .map(|r| Relation {
            id: r.id,
            from: r.from,
            to: r.to,
            label: r.label,
            op: r.op,
            tech: r.tech,
            place: place(o, r.place.as_ref()),
            types: crumbs(r.types),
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
            "project" => Ok(self.view_value(arg(source, args, 1)?)),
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
            // The operations an arrow from `from` to `to` may have (SPEC §9.4), from the last valid model.
            "relationOps" => {
                let (from, to) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let ops = self
                    .valid
                    .as_ref()
                    .and_then(|p| p.output.model.as_ref())
                    .map(|m| dim::edit::relation_ops(m, from, to))
                    .unwrap_or_default();
                Ok(ops
                    .iter()
                    .map(|o| o.as_str().to_string())
                    .collect::<Vec<_>>()
                    .to_value())
            }
            "nameCheck" => {
                let (raw, current) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let (name, error) = match self.project.check_name(raw, current) {
                    Ok(name) => (name, String::new()),
                    Err(e) => (String::new(), e.for_language(arg(source, args, 3)?).to_string()),
                };
                Ok(NameCheck { name, error }.to_value())
            }
            "compile" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let zoom = number(source, args, 2)? as f32;
                let flow = arg(source, args, 3)?;
                Ok(self.compiled(
                    file,
                    text,
                    zoom,
                    flow,
                    arg(source, args, 5)?,
                    args.get(6).and_then(Value::as_str).unwrap_or(""),
                ))
            }
            "outline" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let (toggled, query) = (arg(source, args, 2)?, arg(source, args, 3)?);
                let out = self.model_for(file, text);
                Ok(outline_value(out, toggled, query))
            }
            "element" => {
                let (id, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.model_for(file, text);
                Ok(element_value(out, id, arg(source, args, 4)?))
            }
            "flowInfo" => {
                let (id, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.model_for(file, text);
                Ok(flow_value(out, id, arg(source, args, 4)?))
            }
            "edgeInfo" => {
                let (sources, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.model_for(file, text);
                Ok(edge_value(out, sources, arg(source, args, 4)?))
            }
            "keyboard" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let start = number(source, args, 2)? as usize;
                let end = number(source, args, 3)? as usize;
                let out = self.model_for(file, text);
                Ok(keyboard::edits(file, text, start, end, out).to_value())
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
                Ok(Highlight {
                    text: text.to_string(),
                    spans,
                }
                .to_value())
            }
            s if MUTATIONS.contains(&s) => Err(DataError::Unavailable("storage is unavailable during bake".into())),
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }

    fn answer(&mut self, _store: &mut Store, source: &str, args: &[Value]) -> Result<Answer, DataError> {
        match source {
            "load" if args.is_empty() => Ok(self.start_load()),
            "load" => Err(DataError::BadArguments(source.into())),
            s if MUTATIONS.contains(&s) => self.mutate(source, args),
            _ => self.query(source, args).map(Answer::Now),
        }
    }

    fn parse(
        &mut self,
        _store: &mut Store,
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
                Err(e) => refusal(save_error(name, &e)),
            }));
        }
        Ok(self.advance(source, outcome))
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
