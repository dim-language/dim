mod architecture;
mod args;
mod checkout;
mod diff;
mod formatting;
mod project;
mod render;
mod simulate;
mod sources;

use args::Command;
use std::io::{self, BufWriter, Write};
use std::process::ExitCode;
use std::time::Instant;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let command = match args::parse(&args) {
        Ok(command) => command,
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(2);
        }
    };
    let mut stdout = BufWriter::with_capacity(65536, io::stdout().lock());
    match run(command, &mut stdout).and_then(|code| stdout.flush().map(|_| code)) {
        Ok(code) => code,
        Err(e) if e.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: can't write stdout: {e}");
            ExitCode::from(2)
        }
    }
}

fn run(command: Command, out: &mut impl Write) -> io::Result<ExitCode> {
    match command {
        Command::Help(text) => writeln!(out, "{text}")?,
        Command::Version => writeln!(
            out,
            "dim {} (language {})",
            env!("CARGO_PKG_VERSION"),
            dim::model::VERSION
        )?,
        Command::Diff(args) => return Ok(tool(diff::run(&args))),
        Command::Render(args, dev) => return Ok(tool(render::run(&args, dev))),
        Command::Simulate {
            path,
            relation,
            outage_ms,
        } => {
            let (model, _, _) = match project::compile(&path) {
                Ok(result) => result,
                Err(code) => return Ok(code),
            };
            let Some(rel) = model.relations.iter().find(|r| r.id == relation) else {
                return Ok(tool(Err(format!("unknown relation `{relation}`"))));
            };
            if rel.op.is_structural() {
                return Ok(tool(Err(format!("cannot simulate structural relation `{relation}`"))));
            }
            simulate::trace(rel, outage_ms, out)?;
        }
        Command::Lint { path, strict } => {
            let (model, _, refs) = match project::compile(&path) {
                Ok(result) => result,
                Err(code) => return Ok(code),
            };
            return Ok(architecture::lint(&model, &refs, strict));
        }
        Command::Init(folder) => return Ok(project::init(&folder)),
        Command::Format { paths, mode } => return formatting::run(&paths, mode, out),
        Command::Parse { path, compact, spans } => {
            let (mut model, _, _) = match project::compile(&path) {
                Ok(result) => result,
                Err(code) => return Ok(code),
            };
            if !spans {
                model.spans = None;
            }
            let write = if compact {
                serde_json::to_writer
            } else {
                serde_json::to_writer_pretty
            };
            write(&mut *out, &model)?;
            writeln!(out)?;
        }
        Command::Check { path, sources, verbose } => {
            let started = Instant::now();
            let (model, folder, _) = match project::compile(&path) {
                Ok(result) => result,
                Err(code) => return Ok(code),
            };
            if let Some(roots) = sources {
                let errors = sources::check(&model, &roots, &mut checkout::Local::new(&folder));
                if !errors.is_empty() {
                    for error in &errors {
                        eprintln!("{error}");
                    }
                    return Ok(failed(errors.len()));
                }
            }
            if verbose {
                eprintln!(
                    "checked `{path}` in {:.2} ms (elements: {}, relations: {}, flows: {})",
                    started.elapsed().as_secs_f64() * 1000.0,
                    model.elements.len(),
                    model.relations.len(),
                    model.flows.len()
                );
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn tool(result: Result<(), String>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("error: {message}");
            ExitCode::from(2)
        }
    }
}

fn failed(n: usize) -> ExitCode {
    eprintln!("failed: {n} error{}", if n == 1 { "" } else { "s" });
    ExitCode::from(1)
}
