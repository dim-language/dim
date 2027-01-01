//! Cache diagnostics for the current texts and retain the last valid map for editing.
use super::{view, Project};
use dim::{
    edit::EditCommand,
    i18n::Localized,
    map::{DeploymentMap, ZoomLayout},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

struct ParsedProject {
    entry: String,
    texts: HashMap<String, String>,
    output: dim::Output,
    layout: Option<ZoomLayout>,
}

#[derive(Default)]
pub(super) struct Compilation {
    /// What was open at the last ask, for the zoom's hysteresis.
    open: HashSet<String>,
    deployment: Option<(String, ZoomLayout)>,
    /// The current parse provides diagnostics, even if the model has errors.
    parsed: Option<Arc<ParsedProject>>,
    /// The map, its side panels, and edits share the last valid model and its source positions.
    valid: Option<Arc<ParsedProject>>,
}

impl Compilation {
    /// The project's texts with `text` typed over `file`, as the compiler reads them.
    fn texts_with(project: &Project, file: &str, text: &str) -> HashMap<String, String> {
        let mut texts = project.texts();
        if texts.contains_key(file) {
            texts.insert(file.to_string(), text.to_string());
        }
        texts
    }

    fn parse(&mut self, project: &Project, file: &str, text: &str) {
        if project.files.is_empty() {
            self.clear();
            return;
        }
        if self.parsed.as_ref().is_some_and(|p| p.entry != project.entry) {
            self.clear();
        }
        let entry = &project.entry;
        let texts = Self::texts_with(project, file, text);
        if self
            .parsed
            .as_ref()
            .is_some_and(|p| &p.entry == entry && p.texts == texts)
        {
            return;
        }
        let output = view::parse(entry, &texts);
        let layout = output.model.as_ref().map(view::full_layout);
        let parsed = Arc::new(ParsedProject {
            entry: entry.clone(),
            texts,
            output,
            layout,
        });
        if parsed.layout.is_some() {
            self.deployment = None;
            self.valid = Some(parsed.clone());
        }
        self.parsed = Some(parsed);
    }

    pub(super) fn model_for(&mut self, project: &Project, file: &str, text: &str) -> Option<&dim::Output> {
        self.parse(project, file, text);
        self.valid.as_deref().or(self.parsed.as_deref()).map(|p| &p.output)
    }

    /// Another project or entry: what compiled before says nothing about it.
    pub(super) fn clear(&mut self) {
        self.parsed = None;
        self.valid = None;
        self.open.clear();
        self.deployment = None;
    }

    pub(super) fn valid_model(&self) -> Option<&dim::model::Model> {
        self.valid.as_ref()?.output.model.as_ref()
    }

    /// Plan an edit on the map and make it, as typing: planned from the last texts that compiled, checked by
    /// the compiler, then carried over to the texts as they are now (which may have errors). Returns
    /// whether it changed any files and the element to show afterwards.
    pub(super) fn apply(
        &mut self,
        project: &mut Project,
        command: EditCommand<'_>,
    ) -> Result<(bool, String), Localized> {
        // Compile what is there now: when it compiles, it is what the edit starts from.
        let entry = project.entry.clone();
        let entry_text = project.files.get(&entry).map(|f| f.text.clone()).unwrap_or_default();
        self.parse(project, &entry, &entry_text);
        let no_map = || Localized::new("There is no map to edit yet.", "Belum ada peta untuk diedit.");
        let valid = self.valid.as_ref().ok_or_else(no_map)?;
        let model = valid.output.model.as_ref().ok_or_else(no_map)?;
        let base = dim::edit::Base {
            entry: &entry,
            valid: &valid.texts,
            model,
        };
        let plan = command.plan(&base)?;
        let focus = plan.focus.clone().unwrap_or_default();
        if plan.files.is_empty() {
            return Ok((false, focus));
        }
        let changes = dim::edit::carry(&plan.what, &valid.texts, &project.texts(), plan.files)?;
        project.rewrite(plan.label, changes);
        Ok((true, focus))
    }

    pub(super) fn render(
        &mut self,
        project: &Project,
        file: &str,
        text: &str,
        zoom: f32,
        selection: (&str, &str),
        language: &str,
    ) -> (view::Compiled, Vec<view::ViewDiag>, bool) {
        self.parse(project, file, text);
        let Some(current) = self.parsed.as_deref() else {
            return (view::Compiled::empty(), Vec::new(), true);
        };
        let (flow, environment) = selection;
        if self.deployment.as_ref().map_or("", |d| d.0.as_str()) != environment {
            self.open.clear();
            self.deployment = None;
        }
        let shown = self
            .valid
            .as_deref()
            .and_then(|p| {
                if !environment.is_empty() {
                    if let Some(map) = DeploymentMap::new(p.output.model.as_ref()?, environment) {
                        let (_, camera) = self
                            .deployment
                            .get_or_insert_with(|| (environment.into(), map.zoom_layout(0.45)));
                        return Some(view::deployment(&p.output, &map, camera, zoom, &self.open, language));
                    }
                }
                Some(view::render(
                    &p.output,
                    p.layout.as_ref()?,
                    zoom,
                    flow,
                    &self.open,
                    language,
                ))
            })
            .unwrap_or_else(view::Compiled::empty);
        self.open.clone_from(&shown.open);
        (shown, view::diagnostics(&current.output), current.layout.is_some())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deployment_keeps_last_valid_zoom_and_rebuilds_after_source_edits() {
        let project = Project::example();
        let file = project.entry.as_str();
        let source = &project.files[file].text;
        let mut compilation = Compilation::default();
        let mut show = |text: &str, scale, env: &str| compilation.render(&project, file, text, scale, ("", env), "en");
        let (full, _, ok) = show(source, 2., "production");
        assert!(ok);
        assert_eq!(full.environment, "production");
        let api = full.boxes.iter().find(|b| b.id == "aws.cluster.apiPods").unwrap();
        assert_eq!(api.kind_label, "Deploy × 3");
        assert_eq!(api.file, "main.dim");
        assert!(api.end > api.start);
        let (closed, diagnostics, ok) = show("broken", 0.1, "production");
        assert!(!ok && !diagnostics.is_empty());
        assert_eq!(closed.environment, full.environment);
        assert_eq!(closed.width, full.width);
        assert!(!closed.boxes.iter().any(|b| b.id == api.id));
        let changed = source.replace("replicas 3;", "replicas 6;");
        let (edited, _, ok) = show(&changed, 2., "production");
        assert!(ok);
        assert!(edited
            .boxes
            .iter()
            .any(|b| b.id == api.id && b.kind_label == "Deploy × 6"));
        let renamed = changed.replace("environment production", "environment staging");
        let (software, _, ok) = show(&renamed, 1., "production");
        assert!(ok);
        assert!(software.environment.is_empty());
        assert!(software.boxes.iter().any(|b| b.id == "shop.api"));
        let (staging, _, ok) = show(&renamed, 1.5, "staging");
        assert!(ok);
        assert_eq!(staging.environment, "staging");
    }
}
