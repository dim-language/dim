//! Run Lean only on explicit request. Bindings identify files, never theorem statements.
use dim::model::{Element, Model, TypeRef, within};
use serde_json::json;
use std::{
    collections::HashMap,
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::{Command, ExitCode},
};

fn type_name(ty: &TypeRef) -> String {
    match ty {
        TypeRef::Primitive(p) => p.as_str().into(),
        TypeRef::Ref(id) => id.clone(),
        TypeRef::List(inner) => format!("{}[]", type_name(inner)),
        TypeRef::Optional(inner) => format!("{}?", type_name(inner)),
        TypeRef::Map(pair) => format!("map<{}, {}>", type_name(&pair.key), type_name(&pair.value)),
    }
}

fn export(model: &Model) -> String {
    // Only resolved Dim identifiers and vocabulary enter Lean syntax. No user prose or paths.
    let mut text = String::from("namespace DimModel\n\ndef elements : List (String × String) := [\n");
    for e in &model.elements {
        text.push_str(&format!("  ({:?}, {:?}),\n", e.id(), e.keyword()));
    }
    text.push_str("]\n\ndef relations : List (String × String × String × String) := [\n");
    for r in &model.relations {
        text.push_str(&format!(
            "  ({:?}, {:?}, {:?}, {:?}),\n",
            r.id,
            r.from,
            r.op.as_str(),
            r.to
        ));
    }
    text.push_str("]\n\ndef containerRoles : List (String × String) := [\n");
    for e in &model.elements {
        if let Element::Container(c) = e {
            text.push_str(&format!("  ({:?}, {:?}),\n", e.id(), c.role.as_str()));
        }
    }
    text.push_str("]\n\ndef dataFlows : List (String × String × String) := [\n");
    for r in &model.relations {
        for data in &r.data {
            text.push_str(&format!(
                "  ({:?}, {:?}, {:?}),\n",
                r.id,
                data.dir.as_str(),
                type_name(&data.ty)
            ));
        }
    }
    text.push_str("]\n\nend DimModel\n");
    text
}

struct Scratch(PathBuf);
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn lean(root: &Path, dir: &Path) -> io::Result<Command> {
    let mut cmd = Command::new("lean");
    let paths = env::var_os("LEAN_PATH").unwrap_or_default();
    let search = std::iter::once(dir.to_owned()).chain(env::split_paths(&paths).filter(|p| !p.as_os_str().is_empty()));
    cmd.current_dir(root)
        .env("LEAN_PATH", env::join_paths(search).map_err(io::Error::other)?)
        .arg("-DwarningAsError=true");
    Ok(cmd)
}

fn prepare(root: &Path, model: &Model) -> io::Result<Scratch> {
    let dir = env::temp_dir().canonicalize()?.join(format!(
        "dim-lean-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ));
    fs::create_dir(&dir)?;
    let scratch = Scratch(dir);
    let src = scratch.0.join("DimModel.lean");
    fs::write(&src, export(model))?;
    let output = lean(root, &scratch.0)?
        .arg(format!("--root={}", scratch.0.display()))
        .arg("-o")
        .arg(src.with_extension("olean"))
        .arg(src)
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "could not compile generated DimModel.lean: {}",
            messages(&output)
        )));
    }
    Ok(scratch)
}

fn proof(root: &Path, file: &str) -> io::Result<PathBuf> {
    let path = root.join(file).canonicalize()?;
    if !path.starts_with(root) || !path.is_file() || path.extension().is_none_or(|s| s != "lean") {
        return Err(io::Error::other("expected a .lean file inside the entry directory"));
    }
    Ok(path)
}

fn messages(output: &std::process::Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn check_file(root: &Path, dir: &Path, path: &Path) -> (bool, String) {
    match lean(root, dir).and_then(|mut cmd| cmd.arg(path).output()) {
        Ok(output) => (output.status.success(), messages(&output)),
        Err(err) => (false, format!("error: lean: {err}")),
    }
}

pub fn run(args: &[String], out: &mut impl Write) -> io::Result<ExitCode> {
    let usage = || {
        eprintln!(
            "error: expected dim verify <file.dim> [--scope <id>] [--list] [--json] or dim verify <file.dim> --export-lean"
        );
        Ok(ExitCode::from(2))
    };
    let (mut entry, mut scope, mut list, mut emit) = (None, None, false, false);
    let mut json = false;
    let mut args = args.iter().map(String::as_str);
    while let Some(arg) = args.next() {
        match arg {
            "--scope" if scope.is_none() => {
                let Some(id) = args.next().filter(|s| !s.starts_with('-')) else {
                    return usage();
                };
                scope = Some(id);
            }
            "--json" if !json => json = true,
            "--list" if !list => list = true,
            "--export-lean" if !emit => emit = true,
            s if !s.starts_with('-') && entry.is_none() => entry = Some(s),
            _ => return usage(),
        }
    }
    let Some(entry) = entry else { return usage() };
    if emit && (json || list || scope.is_some()) {
        return usage();
    }
    let (output, folder) = match crate::project::compile_output(entry) {
        Ok(project) => project,
        Err(code) => return Ok(code),
    };
    if json && output.has_errors() {
        crate::report::write(
            out,
            "verify",
            json!({"diagnostics": crate::report::diagnostics(&output), "bindings": [], "summary": null}),
        )?;
        return Ok(ExitCode::FAILURE);
    }
    let (model, folder, _) = match crate::project::compiled(output, folder) {
        Ok(project) => project,
        Err(code) => return Ok(code),
    };
    if emit {
        write!(out, "{}", export(&model))?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(id) = scope
        && model.element(id).is_none()
    {
        eprintln!("error: unknown verification scope `{id}`");
        return Ok(ExitCode::from(2));
    }
    let root = env::current_dir()?.join(folder).canonicalize()?;
    let mut scratch = None;
    let mut results = HashMap::new();
    let mut bindings = Vec::new();
    let mut failures = 0;
    let mut checked = 0;
    let mut unknown = 0;
    for e in &model.elements {
        let Some(binding) = &e.base().verify else { continue };
        if scope.is_some_and(|id| !within(e.id(), id)) {
            continue;
        }
        let file = &binding.lean;
        let (status, message) = if list {
            ("listed", String::new())
        } else {
            match proof(&root, file) {
                Err(err) => ("failed", err.to_string()),
                Ok(path) => match scratch.get_or_insert_with(|| prepare(&root, &model)) {
                    Err(err) => ("unknown", format!("cannot prepare Lean 4: {err}")),
                    Ok(dir) => {
                        let (passed, message) = results
                            .entry(path.clone())
                            .or_insert_with(|| check_file(&root, &dir.0, &path));
                        (if *passed { "checked" } else { "failed" }, message.clone())
                    }
                },
            }
        };
        match status {
            "checked" => checked += 1,
            "failed" => failures += 1,
            "unknown" => unknown += 1,
            _ => {}
        }
        if !json {
            if list {
                writeln!(out, "{} -> {file}", e.id())?;
            } else {
                if !message.is_empty() {
                    eprintln!("{}", message.trim_end());
                }
                writeln!(out, "{status} {} ({file})", e.id())?;
            }
            out.flush()?;
        }
        bindings.push(json!({"id":e.id(),"file":file,"status":status,"message":message}));
    }
    if json {
        crate::report::write(
            out,
            "verify",
            json!({"diagnostics":[],"bindings":bindings,
                "summary":{"checked":checked,"unknown":unknown,"failed":failures,"listed":if list {bindings.len()} else {0}}
            }),
        )?;
    } else if bindings.is_empty() {
        writeln!(out, "No Lean bindings in scope.")?;
    }
    Ok(if failures + unknown == 0 {
        ExitCode::SUCCESS
    } else if json {
        ExitCode::FAILURE
    } else {
        crate::failed(failures + unknown)
    })
}
