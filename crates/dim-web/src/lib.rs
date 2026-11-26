//! WASM binding for the dim SDK (the `dim` crate): the compiler, the formatter, and the map's state and
//! view model. Every function here only moves JSON across; the rules and the text live in `dim`.

use std::collections::HashMap;

use dim::diag::{Diagnostic, Severity, SourceFile};
use dim::i18n::Lang;
use dim::load::MemLoader;
use dim::map::{MapView, Tree, ZoomLayout, view};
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
    /// Pesan dalam bahasa Inggris.
    message: &'a str,
    /// Pesan yang sama dalam bahasa Indonesia.
    message_id: &'a str,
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
        message_id: &d.message_id,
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
        let message = format!("can't read file `{entry}`");
        let message_id = format!("file `{entry}` tidak bisa dibaca");
        return json(Compiled {
            model: None,
            diagnostics: vec![WebDiagnostic {
                file: entry,
                severity: "error",
                code: "E601",
                message: &message,
                message_id: &message_id,
                line: 1,
                col: 1,
                end_line: 1,
                end_col: 1,
            }],
            files: vec![],
        });
    };
    let out = dim::compile_with(entry, &text, &MemLoader { files });
    // Lokasi sumber dikirim terpisah lewat `spans` (SPEC §16.7), bukan di dalam elemen.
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

/// JSON Schema model 0.6 (SPEC §16), sama dengan `model.schema.json`.
#[wasm_bindgen(js_name = modelSchema)]
pub fn model_schema() -> String {
    dim::model::schema_json()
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
struct Zoomed {
    changed: bool,
    state: MapView,
}

/// One compiled model with its full layout. The map's state ([`MapView`]) goes in and out as JSON, so the
/// page keeps it and can render the first frame on the server with the same calls.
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

    /// Everything drawn for `state`, with its text in `language` ("id" or "en").
    pub fn view(&self, state: &str, language: &str) -> Result<String, JsError> {
        let state: MapView = from_json(state)?;
        json(view(&Tree::new(&self.model), &self.zoom, &state, Lang::parse(language)))
    }

    /// Open and close elements for `scale`: `{ changed, state }`.
    #[wasm_bindgen(js_name = atZoom)]
    pub fn at_zoom(&self, state: &str, scale: f32) -> Result<String, JsError> {
        let mut state: MapView = from_json(state)?;
        let changed = state.at_zoom(&self.zoom, &Tree::new(&self.model), scale);
        json(Zoomed { changed, state })
    }

    #[wasm_bindgen(js_name = selectFlow)]
    pub fn select_flow(&self, state: &str, id: &str) -> Result<String, JsError> {
        let mut state: MapView = from_json(state)?;
        state.select_flow(id);
        json(state)
    }

    pub fn pin(&self, state: &str, route: usize) -> Result<String, JsError> {
        let mut state: MapView = from_json(state)?;
        state.pin(route);
        json(state)
    }

    /// Carry a state made for another model over to this one.
    pub fn carry(&self, state: &str) -> Result<String, JsError> {
        let mut state: MapView = from_json(state)?;
        state.carry(&Tree::new(&self.model));
        json(state)
    }

    /// The element that shows `id` in `state`: itself, or its closed ancestor.
    pub fn visible(&self, state: &str, id: &str) -> Result<String, JsError> {
        let state: MapView = from_json(state)?;
        Ok(Tree::new(&self.model).visible(&state.expanded_set(), id).to_owned())
    }

    #[wasm_bindgen(js_name = boxOf)]
    pub fn box_of(&self, id: &str) -> Result<String, JsError> {
        json(self.zoom.box_of(id))
    }

    #[wasm_bindgen(js_name = openingScale)]
    pub fn opening_scale(&self, id: &str) -> f32 {
        self.zoom.opening_scale(id)
    }
}
