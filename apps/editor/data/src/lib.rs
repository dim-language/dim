//! The editor's data: the open project (`project.rs`), read and written through storage requests the host
//! runs, and the compiler and map (`view.rs`) over it. `app.contract` asks for all of it.
//!
//! Reading or writing is a job: a queue of steps, one storage request each, kept per source between
//! `answer` and the `parse` calls that bring each step's reply.

mod keyboard;
mod project;
mod view;

mod commands;
mod compilation;
mod persistence;
mod presentation;
mod queries;
pub mod session;

use commands::MUTATIONS;
use dim::i18n::Localized;
use exact_runner::{Answer, DataError, DataSource, Outcome, Store, Value};
use persistence::{save_error, storage_reply, GRANTS};
pub use project::{Conflict, Kind, Project, Stat, LOCAL_ROOT};
pub use session::DimEditor;
use std::collections::{HashMap, HashSet};

#[allow(dead_code, clippy::all)]
mod shapes {
    include!(concat!(env!("OUT_DIR"), "/shapes.rs"));
}
use shapes::{ContractValue, Reply};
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

impl DataSource for DimEditor {
    fn grants(&self) -> &str {
        GRANTS
    }

    fn query(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        self.read_source(source, args)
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
