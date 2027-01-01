//! Opt-in, static checks. Never load a build system, expand a macro or follow a URL.
use dim::model::{Element, Model, Protocol};
use std::path::Path;

#[derive(Default, serde::Serialize)]
pub struct Counts {
    pub checked: usize,
    pub unknown: usize,
    pub failed: usize,
}

#[derive(Default, serde::Serialize)]
pub struct Report {
    pub paths: Counts,
    pub symbols: Counts,
    pub openapi: Counts,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl Report {
    pub fn summary(&self) -> String {
        let mut summary = String::new();
        for (label, counts) in [
            ("paths", &self.paths),
            ("symbols", &self.symbols),
            ("openapi", &self.openapi),
        ] {
            summary.push_str(&format!(
                "{label}: {} checked, {} unknown, {} failed\n",
                counts.checked, counts.unknown, counts.failed
            ));
        }
        summary
    }

    // Count a target once, even when multiple members differ.
    pub fn target(&mut self, category: fn(&mut Self) -> &mut Counts, check: impl FnOnce(&mut Self)) {
        let start = (self.errors.len(), self.warnings.len());
        check(self);
        if self.errors.len() > start.0 {
            category(self).failed += 1;
        } else if self.warnings.len() > start.1 {
            category(self).unknown += 1;
        } else {
            category(self).checked += 1;
        }
    }
}

fn report(model: &Model, element: &Element, at: &str, issue: &str, results: &mut Report) {
    let location = model
        .spans
        .as_ref()
        .and_then(|s| s.elements.get(element.id()))
        .map(crate::sources::location)
        .unwrap_or_default();
    let message = format!("{}: {issue} ({at})\n{location}", element.id());
    if issue.starts_with("unknown:") {
        results.warnings.push(format!("warning: {message}"));
    } else {
        results.errors.push(format!("error: {message}"));
    }
}

mod document;
mod openapi;
mod rust;
mod symbols;
mod typescript;
pub use symbols::Symbols;

pub fn openapi(model: &Model, path: &Path, results: &mut Report) -> Result<(), String> {
    let doc = document::load(path)?;
    if !doc["openapi"].as_str().is_some_and(|v| v.starts_with("3.")) || !doc["paths"].is_object() {
        return Err("expected OpenAPI 3 with a paths object".into());
    }
    for element in &model.elements {
        let Element::Endpoint(endpoint) = element else { continue };
        let Protocol::Http(http) = &endpoint.protocol else {
            continue;
        };
        let method = http.method.as_str();
        let pointer = http.full_path.replace('~', "~0").replace('/', "~1");
        let at = format!("{}#/paths/{pointer}/{method}", path.display());
        let item = &doc["paths"][&http.full_path];
        results.target(
            |r| &mut r.openapi,
            |results| {
                for problem in openapi::contract(&doc, model, endpoint, http, item) {
                    report(model, element, &at, &problem, results);
                }
            },
        );
    }
    Ok(())
}
