pub type Roots = BTreeMap<String, PathBuf>;
use dim::model::{Model, SourceSpan};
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
pub fn check(model: &Model, given: &Roots, local: &mut impl Checkout) -> Vec<String> {
    let mut errors = Vec::new();
    for id in given.keys() {
        if !model.config.roots.iter().any(|r| &r.id == id) {
            errors.push(format!(
                "error: `--root {id}=...`: there's no root `{id}` in `dim.config`"
            ));
        }
    }
    let mut checkouts: BTreeMap<&str, Option<PathBuf>> = BTreeMap::new();
    for element in &model.elements {
        let Some(source) = &element.base().source else { continue };
        let checkout = checkouts.entry(source.root.as_str()).or_insert_with(|| {
            let root = model.config.roots.iter().find(|r| r.id == source.root)?;
            let found = given.get(&root.id).cloned().or_else(|| local.find(&root.repo));
            if found.is_none() {
                errors.push(format!(
                    "error: root `{}` ({}) has no local checkout; add `--root {}=<folder>`",
                    root.id, root.repo, root.id
                ));
            }
            found
        });
        let Some(checkout) = checkout else { continue };
        let target = if source.path == "." {
            checkout.clone()
        } else {
            checkout.join(&source.path)
        };
        let problem = match (local.inspect(&target, source.line.is_some()), source.line) {
            (Err(e), _) => e,
            (Ok(Some(n)), Some(line)) if n < line as usize => {
                format!("has only {n} lines, but `line` is {line}")
            }
            _ => continue,
        };
        let at = model
            .spans
            .as_ref()
            .and_then(|s| s.elements.get(element.id()))
            .map(location)
            .unwrap_or_default();
        errors.push(format!(
            "error: source `{}`: `{}:{}` {problem} in `{}`\n{at}",
            element.id(),
            source.root,
            source.path,
            checkout.display()
        ));
    }
    errors
}

fn location(span: &SourceSpan) -> String {
    format!("  --> {}:{}:{}\n", span.file, span.line, span.col)
}
