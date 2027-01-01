pub type Roots = BTreeMap<String, PathBuf>;
use crate::drift::Report;
use dim::model::{Element, Model, SourceSpan};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

pub trait Checkout {
    fn find(&mut self, repo: &str) -> Option<PathBuf>;
    fn inspect(&mut self, path: &Path, count_lines: bool) -> Result<Option<usize>, String>;
}

/// Periksa setiap `source` terhadap checkout lokal root-nya: path harus ada, dan kalau ada `line`, file itu
/// minimal sepanjang itu.
pub fn check(model: &Model, given: &Roots, local: &mut impl Checkout, symbols: bool) -> Report {
    let mut results = Report::default();
    for id in given.keys() {
        if !model.config.roots.iter().any(|r| &r.id == id) {
            results.errors.push(format!(
                "error: `--root {id}=...`: there's no root `{id}` in `dim.config`"
            ));
        }
    }
    let mut checkouts: BTreeMap<&str, Option<PathBuf>> = BTreeMap::new();
    let mut symbols = symbols.then(|| crate::drift::Symbols::new(model));
    for element in &model.elements {
        let Some(source) = &element.base().source else { continue };
        let checkout = checkouts.entry(source.root.as_str()).or_insert_with(|| {
            let root = model.config.roots.iter().find(|r| r.id == source.root)?;
            let found = given.get(&root.id).cloned().or_else(|| local.find(&root.repo));
            if found.is_none() {
                results.errors.push(format!(
                    "error: root `{}` ({}) has no local checkout; add `--root {}=<folder>`",
                    root.id, root.repo, root.id
                ));
            }
            found
        });
        let symbol = symbols.as_mut().filter(|_| matches!(element, Element::Code(_)));
        let Some(checkout) = checkout else {
            results.paths.failed += 1;
            results.symbols.unknown += usize::from(symbol.is_some());
            continue;
        };
        let target = if source.path == "." {
            checkout.clone()
        } else {
            checkout.join(&source.path)
        };
        // Resolve symlinks before either the parser or the line counter opens the file.
        if let Ok(path) = target.canonicalize() {
            if !checkout.canonicalize().is_ok_and(|root| path.starts_with(root)) || !(path.is_file() || path.is_dir()) {
                results.errors.push(format!(
                    "error: source `{}`: `{}` is not a regular file or folder inside checkout `{}`",
                    element.id(),
                    target.display(),
                    checkout.display()
                ));
                results.paths.failed += 1;
                results.symbols.unknown += usize::from(symbol.is_some());
                continue;
            }
            if let Some(symbols) = symbol {
                results.target(
                    |r| &mut r.symbols,
                    |results| symbols.check(element, &path, source.line, results),
                );
            }
        } else if symbol.is_some() {
            results.symbols.unknown += 1;
        }
        let problem = match (local.inspect(&target, source.line.is_some()), source.line) {
            (Err(e), _) => e,
            (Ok(Some(n)), Some(line)) if n < line as usize => {
                format!("has only {n} lines, but `line` is {line}")
            }
            _ => {
                results.paths.checked += 1;
                continue;
            }
        };
        results.paths.failed += 1;
        let at = model
            .spans
            .as_ref()
            .and_then(|s| s.elements.get(element.id()))
            .map(location)
            .unwrap_or_default();
        results.errors.push(format!(
            "error: source `{}`: `{}:{}` {problem} in `{}`\n{at}",
            element.id(),
            source.root,
            source.path,
            checkout.display()
        ));
    }
    results
}

pub(crate) fn location(span: &SourceSpan) -> String {
    format!("  --> {}:{}:{}\n", span.file, span.line, span.col)
}
