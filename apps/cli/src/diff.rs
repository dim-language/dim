use dim::diff::{Change, compare};
use dim::load::{FsLoader, Loader};
use serde_json::Value;
use serde_json::json;
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

pub fn run(args: &[String], out: &mut impl Write) -> io::Result<std::process::ExitCode> {
    let mut args = args.to_vec();
    let json = args.iter().position(|a| a == "--json").is_some_and(|i| {
        args.remove(i);
        true
    });
    let invalid = |msg: &str| {
        eprintln!("error: {msg}");
        Ok(std::process::ExitCode::from(2))
    };
    let (base, old, new) = match args.as_slice() {
        [old, new] if !old.starts_with('-') && !new.starts_with('-') => (None, old, new),
        [flag, revision, file] if flag == "--base" && !revision.starts_with('-') && !file.starts_with('-') => {
            (Some(revision.as_str()), file, file)
        }
        _ => return invalid("usage: dim diff <old> <new> [--json] or dim diff --base <git-ref> <file> [--json]"),
    };
    let mut fields = json!({"base":base, "before":old, "after":new, "changes":[], "diagnostics":[]});
    let mut models = Vec::new();
    for (side, path, revision) in [("before", old, base), ("after", new, None)] {
        let result = match compile(path, revision) {
            Ok(output) => output,
            Err(message) => return invalid(&message),
        };
        let Some(model) = result.model else {
            if json {
                fields["failedSide"] = json!(side);
                fields["diagnostics"] = json!(crate::report::diagnostics(&result));
                crate::report::write(out, "diff", fields)?;
            } else {
                let label = revision.map_or_else(|| path.to_owned(), |r| format!("{r}:{path}"));
                eprintln!("{label}:\n{}", result.render_diagnostics());
                return invalid(&format!("can't compile `{label}`"));
            }
            return Ok(std::process::ExitCode::from(2));
        };
        models.push(model);
    }
    let after = models.pop().unwrap();
    let before = models.pop().unwrap();
    if json {
        match dim::diff::compare_located(before, after) {
            Ok(changes) => fields["changes"] = Value::Array(changes),
            Err(message) => return invalid(&message),
        }
        crate::report::write(out, "diff", fields)?;
    } else {
        match compare(before, after) {
            Ok(changes) => writeln!(out, "{}", render(changes))?,
            Err(message) => return invalid(&message),
        }
    }
    Ok(std::process::ExitCode::SUCCESS)
}

fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .current_dir(root)
        .args(args)
        .output()
        .map_err(|e| format!("can't run git: {e}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    String::from_utf8(output.stdout).map_err(|e| format!("invalid UTF-8 from git: {e}"))
}

struct Revision<'a> {
    root: &'a Path,
    commit: String,
}

impl Loader for Revision<'_> {
    fn load(&self, path: &str) -> Result<String, String> {
        // Git resolves :./ relative to the entry directory, even in nested projects.
        git(self.root, &["cat-file", "blob", &format!("{}:./{path}", self.commit)])
    }
}

fn compile(path: &str, base: Option<&str>) -> Result<dim::Output, String> {
    let entry = Path::new(path);
    let name = entry
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| format!("invalid file path `{path}`"))?;
    let root = entry
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let label = base.map_or_else(|| path.to_owned(), |revision| format!("{revision}:{path}"));
    let loader: Box<dyn Loader + '_> = if let Some(revision) = base {
        // Resolve once so a branch update cannot mix files from two commits.
        let commit = git(
            root,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{revision}^{{commit}}"),
            ],
        )
        .map_err(|e| format!("can't resolve Git ref `{revision}`: {e}"))?;
        Box::new(Revision {
            root,
            commit: commit.trim().to_owned(),
        })
    } else {
        Box::new(FsLoader { root: root.to_owned() })
    };
    let text = loader.load(name).map_err(|e| format!("can't read `{label}`: {e}"))?;
    Ok(dim::compile_with(name, &text, loader.as_ref()))
}

fn render(changes: Vec<Change>) -> String {
    if changes.is_empty() {
        return "No semantic changes.".into();
    }
    let display = |value: Option<Value>| value.map_or_else(|| "(absent)".into(), |v| v.to_string());
    changes
        .into_iter()
        .map(|change| match change {
            Change::Added(key) => format!("+ {key}"),
            Change::Removed(key) => format!("- {key}"),
            Change::Moved { from, to } => format!("> {from} -> {to}"),
            Change::Field {
                key,
                field,
                before,
                after,
            } => format!("~ {key}.{field}: {} -> {}", display(before), display(after)),
        })
        .collect::<Vec<_>>()
        .join("\n")
}
