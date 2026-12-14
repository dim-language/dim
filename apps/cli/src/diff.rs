use dim::load::{FsLoader, Loader};
use dim::model::Model;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write};
use std::path::Path;
use std::process::Command;

pub fn run(args: &[String]) -> Result<(), String> {
    let (base, old, new) = match args {
        [old, new] if !old.starts_with('-') && !new.starts_with('-') => (None, old, new),
        [flag, revision, file] if flag == "--base" && !file.starts_with('-') => (Some(revision.as_str()), file, file),
        _ => return Err("usage: dim diff <old> <new> or dim diff --base <git-ref> <file>".into()),
    };
    let before = compile(old, base)?;
    let after = compile(new, None)?;
    let report = compare(before, after)?;
    match writeln!(io::stdout().lock(), "{report}") {
        Err(e) if e.kind() != io::ErrorKind::BrokenPipe => Err(format!("can't write stdout: {e}")),
        _ => Ok(()),
    }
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

fn compile(path: &str, base: Option<&str>) -> Result<Model, String> {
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
    let output = dim::compile_with(name, &text, loader.as_ref());
    if !output.diagnostics.is_empty() {
        eprintln!("{label}:\n{}", output.render_diagnostics());
    }
    output.model.ok_or_else(|| format!("can't compile `{label}`"))
}

type Records = BTreeMap<String, Value>;

fn records(model: Model) -> Result<(Records, BTreeMap<String, String>), String> {
    let mut rows = Records::new();
    let mut stable = BTreeMap::new();
    for element in model.elements {
        let key = format!("element {}", element.id());
        if let Some(id) = element
            .base()
            .meta
            .as_ref()
            .and_then(|meta| meta.get("stableId"))
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            && let Some(other) = stable.insert(id.to_owned(), key.clone())
        {
            return Err(format!("duplicate meta.stableId {id:?} on {other} and {key}"));
        }
        rows.insert(key, serde_json::json!(element));
    }
    for (id, group) in model.architecture.groups {
        rows.insert(format!("group {id}"), serde_json::json!(group));
    }
    for (id, view) in model.architecture.views {
        rows.insert(format!("view {id}"), serde_json::json!(view));
    }
    for (id, decision) in model.architecture.decisions {
        rows.insert(format!("decision {id}"), serde_json::json!(decision));
    }
    for (id, rule) in model.architecture.rules {
        rows.insert(format!("rule {id}"), serde_json::json!(rule));
    }
    for relation in model.relations {
        rows.insert(format!("relation {}", relation.id), serde_json::json!(relation));
    }
    for flow in model.flows {
        rows.insert(format!("flow {}", flow.id), serde_json::json!(flow));
    }
    for mut env in model.environments {
        for item in env.elements.drain(..) {
            rows.insert(format!("deployment {}/{}", env.id, item.id()), serde_json::json!(item));
        }
        for relation in env.relations.drain(..) {
            rows.insert(
                format!("infra relation {}/{}", env.id, relation.id),
                serde_json::json!(relation),
            );
        }
        rows.insert(format!("environment {}", env.id), serde_json::json!(env));
    }
    let config = model.config;
    for (code, level) in config.lint {
        rows.insert(format!("lint {code}"), serde_json::json!({"level":level}));
    }
    for tech in config.techs {
        rows.insert(format!("tech {}", tech.id), serde_json::json!(tech));
    }
    for tag in config.tags {
        rows.insert(format!("tag {}", tag.id), serde_json::json!(tag));
    }
    for root in config.roots {
        rows.insert(format!("root {}", root.id), serde_json::json!(root));
    }
    for scope in config.scopes {
        rows.insert(format!("scope {}", scope.id), serde_json::json!(scope));
    }
    for style in config.styles {
        rows.insert(
            format!("style {}", serde_json::json!(style.selector)),
            serde_json::json!(style),
        );
    }
    Ok((rows, stable))
}

fn compare(before: Model, after: Model) -> Result<String, String> {
    let (mut old, old_ids) = records(before)?;
    let (mut new, new_ids) = records(after)?;
    let mut lines = Vec::new();
    // Pair moves first, including swaps and moves where the old path is reused.
    for (id, from) in old_ids {
        if let Some(to) = new_ids.get(&id)
            && from != *to
        {
            let a = old.remove(&from).unwrap();
            let b = new.remove(to).unwrap();
            lines.push(format!("> {from} -> {}", b["id"].as_str().unwrap()));
            changes(&mut lines, to, &a, &b);
        }
    }
    for key in old.keys().chain(new.keys()).collect::<BTreeSet<_>>() {
        match (old.get(key), new.get(key)) {
            (Some(a), Some(b)) => changes(&mut lines, key, a, b),
            (Some(_), None) => lines.push(format!("- {key}")),
            (None, Some(_)) => lines.push(format!("+ {key}")),
            _ => unreachable!(),
        }
    }
    Ok(if lines.is_empty() {
        "No semantic changes.".into()
    } else {
        lines.join("\n")
    })
}

fn changes(lines: &mut Vec<String>, key: &str, a: &Value, b: &Value) {
    let fields = a.as_object().unwrap().keys().chain(b.as_object().unwrap().keys());
    for field in fields.collect::<BTreeSet<_>>() {
        if field != "id" && a.get(field) != b.get(field) {
            let display = |row: &Value| row.get(field).map_or_else(|| "(absent)".into(), Value::to_string);
            lines.push(format!("~ {key}.{field}: {} -> {}", display(a), display(b)));
        }
    }
}
