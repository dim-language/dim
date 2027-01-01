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
        symbols: bool,
        deny_unknown: bool,
        openapi: Option<PathBuf>,
        verbose: bool,
        json: bool,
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
    Init(PathBuf),
    Verify(Vec<String>),
    Diff(Vec<String>),
    Render(Vec<String>, bool),
    Lint {
        path: String,
        strict: bool,
        json: bool,
    },
    Help(&'static str),
    Version,
}

const HELP: &str = "Usage: dim <command> [options]

  check   Validate a model and optionally verify local sources
  verify  Check linked Lean files in a trusted project
  parse   Export the model as JSON
  fmt     Print, check or rewrite canonical Dim source
  init    Create dim.config and a working main.dim
  dev     Serve an interactive map with live reload
  render  Export a standalone interactive HTML map
  diff    Compare models from files or Git
  lint    Report architecture warnings

Use dim <command> --help for examples or dim --version for version information.
Diagnostics go to stderr. Exit codes: 0 success, 1 validation or formatting failed,
2 invalid arguments or I/O error.";

const CHECK: &str =
    "Usage: dim check <file.dim> [--json] [--verbose] [--sources [--deny-unknown] [--symbols] [--openapi <file>]] [--root <id>=<folder>]...

Validate a model. A successful check is silent by default.
  --json         Write a versioned report to stdout
  -v, --verbose  Show model counts and elapsed time on stderr
  --sources      Check local source paths and line numbers
  --deny-unknown Fail if a source or contract check is inconclusive
  --symbols      Compare Rust and TypeScript declarations with --sources
  --openapi      Compare HTTP operations with OpenAPI 3 JSON or YAML under --sources.
                 Local references must stay inside the input directory.
  --root         Map a configured root to a checkout for --sources.
                 Otherwise Dim looks for a matching Git remote.

Example: dim check main.dim --sources --symbols --root shopRepo=../shop -v";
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
        "check" => Ok(CHECK),
        "verify" => Ok(
            "Usage: dim verify <file.dim> [--scope <id>] [--list] [--json]\n       dim verify <file.dim> --export-lean\n\nRuns Lean on trusted files. --scope includes descendants. --list and --export-lean never run Lean.\nExample: dim verify main.dim --scope shop.api",
        ),
        "parse" => Ok(PARSE),
        "fmt" => Ok(FMT),
        "init" => Ok(INIT),
        "lint" => Ok("Usage: dim lint <file.dim> [--strict] [--json]\nExample: dim lint main.dim --strict"),
        "diff" => Ok(
            "Usage: dim diff <old.dim> <new.dim> [--json] | dim diff --base <ref> <file.dim> [--json]\nExample: dim diff --base HEAD main.dim",
        ),
        "render" => Ok(
            "Usage: dim render <file.dim> [-o <file.html|->] [--view <id> | --environment <id>]\nExample: dim render main.dim -o shop.html",
        ),
        "dev" => Ok(
            "Usage: dim dev [file.dim] [--port <port>] [--view <id> | --environment <id>]\nExample: dim dev main.dim",
        ),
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
        "verify" => return Ok(Command::Verify(rest.to_vec())),
        "diff" => return Ok(Command::Diff(rest.to_vec())),
        "render" | "dev" => return Ok(Command::Render(rest.to_vec(), name == "dev")),
        _ => {}
    }
    let mut strict = false;
    let mut json = false;
    let mut args = rest.iter();
    let mut paths = Vec::new();
    let (mut compact, mut spans, mut sources, mut verbose) = (false, false, false, false);
    let mut roots = Roots::new();
    let mut symbols = false;
    let mut deny_unknown = false;
    let mut openapi = None;
    let mut mode = Mode::Print;
    while let Some(arg) = args.next() {
        match (name.as_str(), arg.as_str()) {
            ("lint" | "check", "--json") if !json => json = true,
            ("lint", "--strict") => strict = true,
            ("check", "--sources") => sources = true,
            ("check", "--deny-unknown") => deny_unknown = true,
            ("check", "--symbols") => symbols = true,
            ("check", "--openapi") => {
                let path = args
                    .next()
                    .filter(|s| !s.starts_with('-') && !s.is_empty() && openapi.is_none())
                    .ok_or_else(|| invalid("expected one --openapi <file>"))?;
                openapi = Some(PathBuf::from(path));
            }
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
            if name == "lint" {
                return Ok(Command::Lint { path, strict, json });
            }
            if name == "parse" {
                return Ok(Command::Parse { path, compact, spans });
            }
            if !sources && !roots.is_empty() {
                return Err(invalid("--root requires --sources"));
            }
            if !sources && deny_unknown {
                return Err(invalid("--deny-unknown requires --sources"));
            }
            if !sources && (symbols || openapi.is_some()) {
                return Err(invalid("--symbols and --openapi require --sources"));
            }
            Ok(Command::Check {
                symbols,
                deny_unknown,
                openapi,
                path,
                sources: sources.then_some(roots),
                verbose,
                json,
            })
        }
    }
}
