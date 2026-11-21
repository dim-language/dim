//! JSON transport for the compiler and shared map engine.

use std::collections::{HashMap, HashSet};

use dim::diag::{Diagnostic, Severity, SourceFile};
use dim::load::MemLoader;
use dim::map::scene::{SceneBox, scene_boxes};
use dim::map::{Badge, FlowStep, LiftedEdge, Tree, ZoomLayout, layout, project_map};
use dim::model::Model;
use serde::Serialize;
use wasm_bindgen::prelude::{JsError, wasm_bindgen};

mod wire;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebDiagnostic<'a> {
    file: &'a str,
    severity: &'static str,
    code: &'static str,
    message: &'a str,
    line: usize,
    col: usize,
    end_line: usize,
    end_col: usize,
}

fn diagnostic<'a>(d: &'a Diagnostic, file: &'a SourceFile) -> WebDiagnostic<'a> {
    let (line, col) = file.line_col(d.span.start);
    let (end_line, end_col) = file.line_col(d.span.end);
    WebDiagnostic {
        file: &file.name,
        severity: match d.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        },
        code: d.code,
        message: &d.message,
        line,
        col,
        end_line,
        end_col,
    }
}

fn json(value: impl Serialize) -> Result<String, JsError> {
    serde_json::to_string(&value).map_err(|e| JsError::new(&e.to_string()))
}

fn from_json<'a, T: serde::Deserialize<'a>>(value: &'a str) -> Result<T, JsError> {
    serde_json::from_str(value).map_err(|e| JsError::new(&e.to_string()))
}

#[derive(Serialize)]
struct Compiled<'a> {
    model: Option<Model>,
    diagnostics: Vec<WebDiagnostic<'a>>,
    files: Vec<&'a str>,
}

#[wasm_bindgen(js_name = compileProject)]
pub fn compile_project(entry: &str, files: &str) -> Result<String, JsError> {
    let files: HashMap<String, String> = from_json(files)?;
    let Some(text) = files.get(entry).cloned() else {
        let message = format!("file tidak ditemukan: {entry}");
        return json(Compiled {
            model: None,
            diagnostics: vec![WebDiagnostic {
                file: entry,
                severity: "error",
                code: "E040",
                message: &message,
                line: 1,
                col: 1,
                end_line: 1,
                end_col: 1,
            }],
            files: vec![],
        });
    };
    let out = dim::compile_with(entry, &text, &MemLoader { files });
    json(Compiled {
        model: out.model,
        diagnostics: out
            .diagnostics
            .iter()
            .map(|d| diagnostic(d, &out.files[d.span.file as usize]))
            .collect(),
        files: out.files.iter().map(|f| f.name.as_str()).collect(),
    })
}

#[derive(Serialize)]
struct Formatted<'a> {
    text: Option<String>,
    diagnostics: Vec<WebDiagnostic<'a>>,
}

#[wasm_bindgen(js_name = formatFile)]
pub fn format_file(name: &str, text: &str) -> Result<String, JsError> {
    match dim::format::format(text) {
        Ok(text) => json(Formatted {
            text: Some(text),
            diagnostics: vec![],
        }),
        Err(errors) => {
            let file = SourceFile::new(name, text);
            json(Formatted {
                text: None,
                diagnostics: errors.iter().map(|d| diagnostic(d, &file)).collect(),
            })
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebRoute {
    #[serde(flatten)]
    edge: LiftedEdge,
    path: Option<String>,
    in_flow: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WebProjection {
    width: f32,
    height: f32,
    boxes: Vec<SceneBox>,
    routes: Vec<WebRoute>,
    flow_steps: Vec<FlowStep>,
    hidden_steps: usize,
    badges: Vec<Badge>,
}

#[wasm_bindgen]
pub struct WebMap {
    model: Model,
    zoom: ZoomLayout,
}

#[wasm_bindgen]
impl WebMap {
    #[wasm_bindgen(constructor)]
    pub fn new(model: &str) -> Result<WebMap, JsError> {
        let model = wire::read_model(model).map_err(|e| JsError::new(&e))?;
        let zoom = ZoomLayout::new(&Tree::new(&model));
        Ok(Self { model, zoom })
    }

    #[wasm_bindgen(js_name = expandedForLevel)]
    pub fn expanded_for_level(&self, level: u8) -> Result<String, JsError> {
        json_ids(Tree::new(&self.model).expanded_for_level(level))
    }

    pub fn expanded(&self, scale: f32, previous: &str) -> Result<String, JsError> {
        let tree = Tree::new(&self.model);
        json_ids(self.zoom.expanded(&tree, scale, &from_json(previous)?))
    }

    pub fn toggle(&self, id: &str, expanded: &str) -> Result<String, JsError> {
        let mut expanded = from_json(expanded)?;
        Tree::new(&self.model).toggle(&mut expanded, id);
        json_ids(expanded)
    }

    pub fn visible(&self, id: &str, expanded: &str) -> Result<String, JsError> {
        let tree = Tree::new(&self.model);
        Ok(tree.visible(&from_json(expanded)?, id).to_owned())
    }

    #[wasm_bindgen(js_name = boxOf)]
    pub fn box_of(&self, id: &str) -> Result<String, JsError> {
        json(self.zoom.box_of(id))
    }

    #[wasm_bindgen(js_name = openingScale)]
    pub fn opening_scale(&self, id: &str) -> f32 {
        self.zoom.opening_scale(id)
    }

    #[wasm_bindgen(js_name = hasChildren)]
    pub fn has_children(&self, id: &str) -> bool {
        Tree::new(&self.model).has_children(id)
    }

    pub fn project(&self, expanded: &str, flow: Option<String>, fixed: bool) -> Result<String, JsError> {
        let tree = Tree::new(&self.model);
        let expanded = from_json(expanded)?;
        let lay = if fixed {
            self.zoom.project(&tree, &expanded)
        } else {
            layout(&tree, &expanded)
        };
        let out = project_map(&tree, lay, &expanded, flow.as_deref());
        json(WebProjection {
            width: out.layout.width,
            height: out.layout.height,
            boxes: scene_boxes(&tree, out.layout.boxes),
            routes: out
                .routes
                .into_iter()
                .map(|route| WebRoute {
                    edge: route.edge,
                    path: route.geometry.map(|g| g.curve.svg_path()),
                    in_flow: route.in_flow,
                })
                .collect(),
            flow_steps: out.flow_steps,
            hidden_steps: out.hidden_steps,
            badges: out.badges,
        })
    }
}

fn json_ids(ids: HashSet<String>) -> Result<String, JsError> {
    let mut ids: Vec<_> = ids.into_iter().collect();
    ids.sort_unstable();
    json(ids)
}
