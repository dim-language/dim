mod architecture;
mod args;
mod checkout;
mod diff;
mod drift;
mod formatting;
mod project;
mod render;
mod report;
mod sources;
mod verify;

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
        Command::Verify(args) => return verify::run(&args, out),
        Command::Diff(args) => return diff::run(&args, out),
        Command::Render(args, dev) => return Ok(tool(render::run(&args, dev))),
        Command::Lint { path, strict, json } => {
            let (model, _, refs) = match report::compile(&path, "lint", json, out)? {
                Ok(result) => result,
                Err(code) => return Ok(code),
            };
            return architecture::lint(&model, &refs, strict, json, out);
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
        Command::Check {
            path,
            sources,
            verbose,
            symbols,
            deny_unknown,
            openapi,
            json,
        } => {
            let started = Instant::now();
            let (model, folder, _) = match report::compile(&path, "check", json, out)? {
                Ok(result) => result,
                Err(code) => return Ok(code),
            };
            let mut drift =
                sources.map(|roots| sources::check(&model, &roots, &mut checkout::Local::new(&folder), symbols));
            if let Some(report) = &mut drift {
                if let Some(path) = openapi
                    && let Err(error) = drift::openapi(&model, &path, report)
                {
                    eprintln!("error: {}: {error}", path.display());
                    return Ok(ExitCode::from(2));
                }
                if verbose {
                    eprint!("{}", report.summary());
                }
                if !json {
                    for issue in report.warnings.iter().chain(&report.errors) {
                        eprintln!("{issue}");
                    }
                }
            }
            if json {
                report::write(out, "check", serde_json::json!({"diagnostics": [], "drift": drift}))?;
            }
            if let Some(report) = drift {
                let unknown = report.paths.unknown + report.symbols.unknown + report.openapi.unknown;
                if deny_unknown && unknown > 0 {
                    if !json {
                        eprintln!("failed: inconclusive checks = {unknown} (--deny-unknown)");
                    }
                    return Ok(ExitCode::FAILURE);
                }
                if !report.errors.is_empty() {
                    return Ok(if json {
                        ExitCode::FAILURE
                    } else {
                        failed(report.errors.len())
                    });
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
