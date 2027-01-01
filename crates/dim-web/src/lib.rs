//! WASM bindings for the shared Dim SDK.

use dim_sdk::i18n::Lang;
use dim_sdk::load::MemLoader;
use dim_sdk::map::{DeploymentMap, MapView, Tree, ZoomLayout, view};
use dim_sdk::model::Model;
use serde::Serialize;
use wasm_bindgen::prelude::{JsError, wasm_bindgen};

fn json(value: impl Serialize) -> Result<String, JsError> {
    serde_json::to_string(&value).map_err(|e| JsError::new(&e.to_string()))
}

fn from_json<'a, T: serde::Deserialize<'a>>(value: &'a str) -> Result<T, JsError> {
    serde_json::from_str(value).map_err(|e| JsError::new(&e.to_string()))
}

#[wasm_bindgen(js_name = compileProject)]
pub fn compile_project(entry: &str, files: &str) -> Result<String, JsError> {
    let loader = MemLoader {
        files: from_json(files)?,
    };
    json(dim_sdk::compile_project(entry, &loader))
}

/// JSON Schema model 0.6 (SPEC §16), sama dengan `model.schema.json`.
#[wasm_bindgen(js_name = modelSchema)]
pub fn model_schema() -> String {
    dim_sdk::model::schema_json()
}

#[wasm_bindgen(js_name = formatFile)]
pub fn format_file(name: &str, text: &str) -> Result<String, JsError> {
    json(dim_sdk::format_file(name, text))
}

/// A null set of open nodes selects the most detailed environment view.
#[wasm_bindgen(js_name = projectDeployment)]
pub fn project_deployment(model: &str, environment: &str, expanded: &str, language: &str) -> Result<String, JsError> {
    let model = Model::from_json(model).map_err(|e| JsError::new(&e))?;
    let map = DeploymentMap::new(&model, environment)
        .ok_or_else(|| JsError::new(&format!("unknown environment `{environment}`")))?;
    let expanded = from_json::<Option<_>>(expanded)?.unwrap_or_else(|| map.expanded_for_depth(map.max_depth()));
    json(map.project(&expanded, Lang::parse(language)))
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
        let model = Model::from_json(model).map_err(|e| JsError::new(&e))?;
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
