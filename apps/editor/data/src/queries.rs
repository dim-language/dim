//! Map read-only requests and SDK results to the host's generated shapes.
use super::presentation::{no_place, place, to_shape};
use super::shapes::{
    Caret, Child, ContractValue, Crumb, EdgeInfo, Element, FileText, FlowInfo, FlowRef, Highlight, KindRule, Link,
    Loaded, NameCheck, Outline, ProjectFile, ProjectView, Relation, Span, StepRow, TreeRow,
};
use super::{arg, keyboard, number, view, DimEditor, MUTATIONS};
use dim::i18n::{Lang, Localized};
use dim::map::{inspect, DeploymentMap, Tree};
use exact_runner::{DataError, Value};
use std::collections::HashSet;

impl DimEditor {
    pub(super) fn loaded_value(&self) -> Value {
        Loaded { rev: self.rev as f64 }.to_value()
    }

    fn view_value(&self, language: &str) -> Value {
        let p = &self.project;
        let used = view::used_files(&p.entry, &p.texts());
        ProjectView {
            entry: p.entry.clone(),
            message: match (p.message.for_language(language), p.outdated()) {
                ("", true) => outdated_note().for_language(language).to_string(),
                (message, _) => message.to_string(),
            },
            outdated: p.outdated(),
            undo: match p.notice {
                true => p.undo_label(language).unwrap_or_default().to_string(),
                false => String::new(),
            },
            undo_label: p.undo_label(language).unwrap_or_default().to_string(),
            redo_label: p.redo_label(language).unwrap_or_default().to_string(),
            rev: self.rev as f64,
            files: p
                .files
                .keys()
                .map(|name| ProjectFile {
                    name: name.clone(),
                    used: used.contains(name),
                })
                .collect(),
        }
        .to_value()
    }

    /// The pure sources: answered from memory, at build time for the first frame and at run time alike.
    pub(super) fn read_source(&mut self, source: &str, args: &[Value]) -> Result<Value, DataError> {
        let optional = |i: usize| args.get(i).and_then(Value::as_str).unwrap_or_default();
        match source {
            "load" => Ok(self.loaded_value()),
            "project" => Ok(self.view_value(arg(source, args, 1)?)),
            "fileText" => {
                let name = arg(source, args, 0)?;
                let (text, serial) = self
                    .project
                    .files
                    .get(name)
                    .map(|f| (f.text.clone(), f.serial as f64))
                    .unwrap_or_default();
                Ok(FileText {
                    name: name.to_string(),
                    text,
                    serial,
                }
                .to_value())
            }
            "freshName" => Ok(Value::str(&self.project.fresh_name())),
            "kindRules" => Ok(kind_rules().to_value()),
            // The operations an arrow from `from` to `to` may have (SPEC §9.4), from the last valid model.
            "relationOps" => {
                let (from, to) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let ops = self
                    .compilation
                    .valid_model()
                    .map(|m| dim::edit::relation_ops(m, from, to))
                    .unwrap_or_default();
                Ok(ops
                    .iter()
                    .map(|o| o.as_str().to_string())
                    .collect::<Vec<_>>()
                    .to_value())
            }
            "nameCheck" => {
                let (raw, current) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let (name, error) = match self.project.check_name(raw, current) {
                    Ok(name) => (name, String::new()),
                    Err(e) => (String::new(), e.for_language(arg(source, args, 3)?).to_string()),
                };
                Ok(NameCheck { name, error }.to_value())
            }
            "compile" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let zoom = number(source, args, 2)? as f32;
                let flow = arg(source, args, 3)?;
                let (map, diags, ok) = self.compilation.render(
                    &self.project,
                    file,
                    text,
                    zoom,
                    (flow, optional(6)),
                    arg(source, args, 5)?,
                );
                Ok(to_shape(&map, &diags, ok, self.compilation.valid_model()).to_value())
            }
            "outline" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let (toggled, query) = (arg(source, args, 2)?, arg(source, args, 3)?);
                let out = self.compilation.model_for(&self.project, file, text);
                Ok(outline_value(out, toggled, query, optional(5), optional(6)))
            }
            "element" => {
                let (id, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.compilation.model_for(&self.project, file, text);
                Ok(element_value(out, id, arg(source, args, 4)?, optional(5)))
            }
            "flowInfo" => {
                let (id, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.compilation.model_for(&self.project, file, text);
                Ok(flow_value(out, id, arg(source, args, 4)?))
            }
            "edgeInfo" => {
                let (sources, file, text) = (arg(source, args, 0)?, arg(source, args, 1)?, arg(source, args, 2)?);
                let out = self.compilation.model_for(&self.project, file, text);
                Ok(edge_value(out, sources, arg(source, args, 4)?, optional(5)))
            }
            "keyboard" => {
                let (file, text) = (arg(source, args, 0)?, arg(source, args, 1)?);
                let start = number(source, args, 2)? as usize;
                let end = number(source, args, 3)? as usize;
                let out = self.compilation.model_for(&self.project, file, text);
                Ok(keyboard::edits(file, text, start, end, out).to_value())
            }
            "caret" => {
                let (text, start) = (arg(source, args, 0)?, number(source, args, 1)?);
                let c = view::caret(text, start);
                Ok(Caret {
                    line: c.line,
                    spans: c
                        .brackets
                        .into_iter()
                        .map(|s| Span {
                            name: s.name.to_string(),
                            start: s.start,
                            end: s.end,
                        })
                        .collect(),
                }
                .to_value())
            }
            "highlight" => {
                let text = arg(source, args, 0)?;
                let colors = view::highlight(text);
                let lines = super::presentation::code_lines(text, &colors);
                let spans = colors
                    .into_iter()
                    .map(|s| Span {
                        name: s.name.to_string(),
                        start: s.start,
                        end: s.end,
                    })
                    .collect();
                Ok(Highlight {
                    lines,
                    text: text.to_string(),
                    spans,
                }
                .to_value())
            }
            s if MUTATIONS.contains(&s) => Err(DataError::Unavailable("storage is unavailable during bake".into())),
            _ => Err(DataError::UnknownSource(source.into())),
        }
    }
}
/// Why an outdated local project shows no map, and the way out.
fn outdated_note() -> Localized {
    let v = dim::model::VERSION;
    Localized::new(
        format!(
            "This project was saved by an earlier editor and has no dim.config, so dim {v} cannot read it. Load the dim {v} example to start again; your files are kept with names ending in .old.dim."
        ),
        format!(
            "Proyek ini disimpan oleh editor versi lama dan tidak punya dim.config, jadi dim {v} tidak bisa membacanya. Muat contoh dim {v} untuk mulai lagi; file-filemu tetap disimpan dengan nama berakhiran .old.dim."
        ),
    )
}

/// What each kind may hold ("" for the top level), from the language's nesting rules, for the "Tambah isi…"
/// menu and sheet.
fn kind_rules() -> Vec<KindRule> {
    std::iter::once(None)
        .chain(dim::model::Kind::ALL.into_iter().map(|k| Some(k.as_str())))
        .map(|parent| KindRule {
            parent: parent.unwrap_or("").to_string(),
            kinds: dim::edit::child_kinds(parent).into_iter().map(str::to_string).collect(),
        })
        .collect()
}

fn crumbs(items: Vec<inspect::Crumb>) -> Vec<Crumb> {
    items.into_iter().map(|c| Crumb { id: c.id, name: c.name }).collect()
}

fn outline_value(out: Option<&dim::Output>, toggled: &str, query: &str, environment: &str, language: &str) -> Value {
    let rows = match out.and_then(|o| o.model.as_ref()) {
        Some(model) => {
            let toggled: HashSet<String> = toggled.lines().filter(|l| !l.is_empty()).map(String::from).collect();
            let rows = match DeploymentMap::new(model, environment) {
                Some(map) => map.outline(&toggled, query, Lang::parse(language)),
                None => inspect::outline(&Tree::new(model), &toggled, query),
            };
            rows.into_iter()
                .map(|r| TreeRow {
                    id: r.id,
                    name: r.name,
                    depth: r.depth as f64,
                    icon: view::kind_icon(r.kind).to_string(),
                    branch: r.branch,
                    open: r.open,
                    external: r.external,
                })
                .collect()
        }
        None => vec![],
    };
    Outline { rows }.to_value()
}

fn element_value(out: Option<&dim::Output>, id: &str, language: &str, environment: &str) -> Value {
    let found = out.and_then(|o| {
        if id.is_empty() {
            return None;
        }
        let model = o.model.as_ref()?;
        let lang = Lang::parse(language);
        let element = match DeploymentMap::new(model, environment) {
            Some(map) => map.inspect(id, lang),
            None => inspect::element(&Tree::new(model), id, lang),
        };
        Some((o, element?))
    });
    match found {
        Some((o, e)) => Element {
            id: e.id,
            name: e.name,
            icon: view::kind_icon(e.node).to_string(),
            node: e.node.to_string(),
            inside: e.inside as f64,
            touching: e.touching as f64,
            kind_label: e.kind_label,
            tech: e.tech,
            description: e.description,
            place: place(o, e.place.as_ref()),
            source: e.source,
            types: crumbs(e.types),
            trail: crumbs(e.trail),
            children: e
                .children
                .into_iter()
                .map(|c| Child {
                    id: c.id,
                    name: c.name,
                    icon: view::kind_icon(c.kind).to_string(),
                    summary: c.summary,
                })
                .collect(),
            links: e
                .links
                .into_iter()
                .map(|l| Link {
                    id: l.id,
                    name: l.name,
                    label: l.label,
                    incoming: l.incoming,
                })
                .collect(),
            flows: e
                .flows
                .into_iter()
                .map(|f| FlowRef {
                    id: f.id,
                    name: f.name,
                    steps: f.steps,
                })
                .collect(),
        },
        None => Element {
            id: String::new(),
            name: String::new(),
            icon: String::new(),
            node: String::new(),
            inside: 0.0,
            touching: 0.0,
            kind_label: String::new(),
            tech: String::new(),
            description: String::new(),
            place: no_place(),
            source: String::new(),
            types: vec![],
            trail: vec![],
            children: vec![],
            links: vec![],
            flows: vec![],
        },
    }
    .to_value()
}

fn flow_value(out: Option<&dim::Output>, id: &str, language: &str) -> Value {
    let found = out.and_then(|o| {
        let tree = Tree::new(o.model.as_ref()?);
        Some((o, inspect::flow(&tree, id, Lang::parse(language))?))
    });
    match found {
        Some((o, f)) => FlowInfo {
            id: f.id,
            name: f.name,
            description: f.description,
            place: place(o, f.place.as_ref()),
            steps: f
                .steps
                .into_iter()
                .map(|s| StepRow {
                    number: s.number,
                    depth: s.depth as f64,
                    label: s.label,
                    route: s.route,
                })
                .collect(),
        },
        None => FlowInfo {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            place: no_place(),
            steps: vec![],
        },
    }
    .to_value()
}

fn edge_value(out: Option<&dim::Output>, sources: &str, language: &str, environment: &str) -> Value {
    let ids: Vec<&str> = sources.lines().filter(|l| !l.is_empty()).collect();
    let Some((o, model)) = out.and_then(|o| Some((o, o.model.as_ref()?))) else {
        return EdgeInfo { relations: vec![] }.to_value();
    };
    let lang = Lang::parse(language);
    let relations = match DeploymentMap::new(model, environment) {
        Some(map) => map.relations(&ids, lang),
        None => inspect::relations(&Tree::new(model), &ids, lang),
    }
    .into_iter()
    .map(|r| Relation {
        id: r.id,
        from: r.from,
        to: r.to,
        label: r.label,
        op: r.op,
        tech: r.tech,
        place: place(o, r.place.as_ref()),
        types: crumbs(r.types),
    })
    .collect();
    EdgeInfo { relations }.to_value()
}
