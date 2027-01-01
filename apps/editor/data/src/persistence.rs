//! Exact storage protocol and pending requests, including recovery in memory.
use super::{project, refusal, reply, DimEditor, Kind, Project, LOCAL_ROOT};
use dim::i18n::Localized;
use exact_runner::{Answer, Outcome, Request, Value};
use serde_json::{json, Value as Json};
use std::collections::VecDeque;
pub(super) const GRANTS: &str = "fs.read app:/data\nfs.write app:/data";

pub(super) fn storage(op: &str, args: Json) -> Request {
    let body = serde_json::to_vec(&json!({ "version": 1, "op": op, "args": args })).unwrap();
    Request::storage(body)
}

pub(super) fn storage_reply(outcome: Outcome) -> Result<Json, String> {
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

pub(super) fn save_error(name: &str, error: &str) -> Localized {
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
pub(super) struct Job {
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

impl DimEditor {
    pub(super) fn start_load(&mut self) -> Answer {
        if self.loaded {
            return Answer::Now(self.loaded_value());
        }
        let mut job = Job::new([Step::ReadDir]);
        job.incoming = Some(Project::empty(LOCAL_ROOT, Kind::Local));
        self.run("load", job)
    }

    /// Write every file with edits, then remove `gone`, as a job for `source`; `done` is the reply's message.
    pub(super) fn sync(&mut self, source: &str, gone: Vec<String>, done: &str) -> Answer {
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
    pub(super) fn advance(&mut self, source: &str, outcome: Outcome) -> Answer {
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
                self.compilation.clear();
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
}
