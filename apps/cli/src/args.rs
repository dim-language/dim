use crate::sources::Roots;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Print,
    Check,
    Write,
}

pub enum Command {
    Check {
        path: String,
        sources: Option<Roots>,
        verbose: bool,
    },
    Parse {
        path: String,
        compact: bool,
        spans: bool,
    },
    Format {
        paths: Vec<PathBuf>,
        mode: Mode,
    },
    Simulate {
        path: String,
        relation: String,
        outage_ms: u64,
    },
    Init(PathBuf),
    Diff(Vec<String>),
    Render(Vec<String>, bool),
    Lint {
        path: String,
        strict: bool,
    },
    Help(&'static str),
    Version,
}

const HELP: &str = "Usage: dim <command> [options]

  check   Validate a model and optionally verify local sources
  parse   Export the model as JSON
  fmt     Print, check or rewrite canonical Dim source
  init    Create dim.config and a working main.dim
  dev     Serve an interactive map with live reload
  render  Export a standalone interactive HTML map
  diff    Compare models from files or Git
  simulate  Trace a temporary outage on one interaction
  lint    Report architecture warnings

Use dim <command> --help for examples or dim --version for version information.
Diagnostics go to stderr. Exit codes: 0 success, 1 validation or formatting failed,
2 invalid arguments or I/O error.";

const CHECK: &str = "Usage: dim check <file.dim> [--verbose] [--sources] [--root <id>=<folder>]...

Validate a model. A successful check is silent by default.
  -v, --verbose  Show model counts and elapsed time on stderr
  --sources      Check local source paths and line numbers
  --root         Map a configured root to a checkout for --sources.
                 Otherwise Dim looks for a matching Git remote.

Example: dim check main.dim --sources --root shopRepo=../shop -v";
const PARSE: &str = "Usage: dim parse <file.dim> [--compact] [--spans]

Print the model as JSON on stdout. Dim reads dim.config beside the entry file
and resolves imports and amendments relative to the file that names them.
  --compact  Print JSON on one line
  --spans    Include source locations

Example: dim parse main.dim --compact > model.json";
const FMT: &str = "Usage: dim fmt [<path>...] [--check | --write]

Print one formatted file to stdout. For folders or multiple files choose a mode.
  --check  Report files that need formatting
  --write  Rewrite changed files in place

Example: dim fmt --check .";
const INIT: &str = "Usage: dim init [<folder>]

Create dim.config and a sample main.dim. Existing files are preserved.

Example: dim init shop";

fn help(name: &str) -> Result<&'static str, String> {
    match name {
        "simulate" => Ok("Usage: dim simulate <file.dim> --relation <id> [--outage <duration>]

Use the relation ID from dim parse. The outage starts at zero and lasts for
a whole number of ms, s, m, h or d. Omit --outage for a healthy baseline.

Example: dim simulate main.dim --relation checkout --outage 5s"),
        "check" => Ok(CHECK),
        "parse" => Ok(PARSE),
        "fmt" => Ok(FMT),
        "init" => Ok(INIT),
        "lint" => Ok("Usage: dim lint <file.dim> [--strict]\nExample: dim lint main.dim --strict"),
        "diff" => Ok(
            "Usage: dim diff <old.dim> <new.dim> | dim diff --base <ref> <file.dim>\nExample: dim diff --base HEAD main.dim",
        ),
        "render" => Ok(
            "Usage: dim render <file.dim> [-o <file.html|->] [--view <id>]\nExample: dim render main.dim -o shop.html",
        ),
        "dev" => Ok("Usage: dim dev [file.dim] [--port <port>] [--view <id>]\nExample: dim dev main.dim"),
        _ => Err(format!("unknown command `{name}`\n{HELP}")),
    }
}

pub fn parse(args: &[String]) -> Result<Command, String> {
    let Some((name, rest)) = args.split_first() else {
        return Err(HELP.into());
    };
    match name.as_str() {
        "-h" | "--help" | "help" => {
            return match rest {
                [] => Ok(Command::Help(HELP)),
                [cmd] => Ok(Command::Help(help(cmd)?)),
                _ => Err("expected dim help [command]".into()),
            };
        }
        "-V" | "--version" if rest.is_empty() => return Ok(Command::Version),
        _ => {}
    }
    let usage = help(name)?;
    if rest.iter().any(|s| matches!(s.as_str(), "-h" | "--help")) {
        return Ok(Command::Help(usage));
    }
    let invalid = |msg: &str| format!("{msg}\nTry `dim {name} --help`.");
    match name.as_str() {
        "diff" => return Ok(Command::Diff(rest.to_vec())),
        "render" | "dev" => return Ok(Command::Render(rest.to_vec(), name == "dev")),
        _ => {}
    }
    let mut relation = None;
    let mut outage_ms = None;
    let mut strict = false;
    let mut args = rest.iter();
    let mut paths = Vec::new();
    let (mut compact, mut spans, mut sources, mut verbose) = (false, false, false, false);
    let mut roots = Roots::new();
    let mut mode = Mode::Print;
    while let Some(arg) = args.next() {
        match (name.as_str(), arg.as_str()) {
            ("simulate", "--relation") => {
                if relation.is_some() {
                    return Err(invalid("duplicate --relation"));
                }
                relation = Some(
                    args.next()
                        .filter(|id| !id.is_empty() && !id.starts_with('-'))
                        .ok_or_else(|| invalid("expected --relation <id>"))?
                        .clone(),
                );
            }
            ("simulate", "--outage") => {
                if outage_ms.is_some() {
                    return Err(invalid("duplicate --outage"));
                }
                outage_ms = Some(
                    args.next()
                        .and_then(|s| crate::simulate::duration_ms(s))
                        .ok_or_else(|| invalid("expected --outage <duration> (e.g. 30s)"))?,
                );
            }
            ("lint", "--strict") => strict = true,
            ("check", "--sources") => sources = true,
            ("check", "-v" | "--verbose") => verbose = true,
            ("check", "--root") => {
                let (id, folder) = args
                    .next()
                    .and_then(|s| s.split_once('='))
                    .filter(|(id, folder)| !id.is_empty() && !id.starts_with('-') && !folder.is_empty())
                    .ok_or_else(|| invalid("expected --root <id>=<folder>"))?;
                roots.insert(id.into(), folder.into());
            }
            ("parse", "--compact") => compact = true,
            ("parse", "--spans") => spans = true,
            ("fmt", "--check" | "--write") => {
                if mode != Mode::Print {
                    return Err(invalid("choose only one of --check or --write"));
                }
                mode = if arg == "--check" { Mode::Check } else { Mode::Write };
            }
            (_, s) if s.starts_with('-') => return Err(invalid(&format!("unknown option `{s}`"))),
            ("fmt", _) => paths.push(arg.clone()),
            _ if paths.is_empty() => paths.push(arg.clone()),
            _ => return Err(invalid(&format!("unexpected path `{arg}`"))),
        }
    }
    match name.as_str() {
        "fmt" => {
            if paths.is_empty() {
                paths.push(".".into());
            }
            let paths: Vec<PathBuf> = paths.into_iter().map(PathBuf::from).collect();
            if mode == Mode::Print && (paths.len() != 1 || paths[0].is_dir()) {
                return Err(invalid("for a folder or several files, use --check or --write"));
            }
            Ok(Command::Format { paths, mode })
        }
        "init" => Ok(Command::Init(paths.pop().unwrap_or_else(|| ".".into()).into())),
        _ => {
            let path = paths.pop().ok_or_else(|| invalid("missing <file.dim>"))?;
            if name == "simulate" {
                return Ok(Command::Simulate {
                    path,
                    relation: relation.ok_or_else(|| invalid("missing --relation <id>"))?,
                    outage_ms: outage_ms.unwrap_or(0),
                });
            }
            if name == "lint" {
                return Ok(Command::Lint { path, strict });
            }
            if name == "parse" {
                return Ok(Command::Parse { path, compact, spans });
            }
            if !sources && !roots.is_empty() {
                return Err(invalid("--root requires --sources"));
            }
            Ok(Command::Check {
                path,
                sources: sources.then_some(roots),
                verbose,
            })
        }
    }
}
