mod dev;

use dim::i18n::Lang;
use dim::load::{FsLoader, Loader};
use dim::map::{
    DeploymentMap, LEVELS, LiftedEdge, MapView, Tree, ZoomLayout, layout, project_map, scene_boxes, text, view,
};
use dim::model::Model;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::collections::HashSet;
use std::fs;
use std::io::{self, Write};
use std::path::Path;

#[derive(Clone, Copy, Default)]
enum Selection<'a> {
    #[default]
    Software,
    View(&'a str),
    Environment(&'a str),
}

pub fn run(args: &[String], dev: bool) -> Result<(), String> {
    let mut args = args.iter().map(String::as_str);
    let (mut file, mut output, mut port) = (None, None, None);
    let mut selection = Selection::Software;
    while let Some(arg) = args.next() {
        let mut value = || {
            args.next()
                .filter(|v| !v.is_empty() && (!v.starts_with('-') || *v == "-"))
                .ok_or_else(|| format!("missing value for {arg}"))
        };
        match arg {
            "--view" | "--environment" => {
                if !matches!(selection, Selection::Software) {
                    return Err("choose only one --view or --environment".into());
                }
                selection = if arg == "--view" {
                    Selection::View(value()?)
                } else {
                    Selection::Environment(value()?)
                };
            }
            "-o" | "--output" if !dev && output.is_none() => output = Some(value()?),
            "--port" if dev && port.is_none() => port = Some(value()?.parse::<u16>().map_err(|_| "invalid port")?),
            _ if arg.starts_with('-') => return Err(format!("unknown or repeated option `{arg}`")),
            _ if file.is_none() => file = Some(Path::new(arg)),
            _ => return Err(format!("unexpected argument `{arg}`")),
        }
    }
    let file = file
        .or_else(|| dev.then_some(Path::new("main.dim")))
        .ok_or("missing <file.dim>")?;
    if dev {
        return dev::serve(file, selection, port.unwrap_or(7878));
    }
    let loader = FsLoader {
        root: file.parent().unwrap_or(Path::new("")).into(),
    };
    let data = compile(file, selection, &loader)?;
    let html = page(&data, "");
    if output == Some("-") {
        return io::stdout().write_all(html.as_bytes()).map_err(|e| e.to_string());
    }
    let target = output.map_or_else(|| file.with_extension("html"), Into::into);
    if !matches!(target.extension().and_then(|s| s.to_str()), Some("html" | "htm")) {
        return Err("output must be an .html or .htm file, or - for stdout".into());
    }
    if target.exists() && target.canonicalize().ok() == file.canonicalize().ok() {
        return Err("output would overwrite the input".into());
    }
    fs::write(&target, html).map_err(|e| format!("can't write `{}`: {e}", target.display()))?;
    eprintln!("created: {}", target.display());
    Ok(())
}

fn compile(file: &Path, selection: Selection<'_>, loader: &impl Loader) -> Result<Value, String> {
    let name = file
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("invalid input filename")?;
    let source = loader
        .load(name)
        .map_err(|e| format!("can't read `{}`: {e}", file.display()))?;
    let out = dim::compile_with(name, &source, loader);
    if out.model.is_none() {
        return Err(out.render_diagnostics());
    }
    if !out.diagnostics.is_empty() {
        eprintln!("{}", out.render_diagnostics());
    }
    let mut model = out.model.unwrap();
    let named = match selection {
        Selection::Environment(id) => return deployment(&model, name, id),
        Selection::View(id) => Some(id),
        Selection::Software => None,
    };
    let (tree, depth) = if let Some(id) = named {
        let paths = crate::architecture::view_members(&model, id)?;
        restrict(&mut model, paths);
        let view = &model.architecture.views[id];
        (Tree::with_depth(&model, view), usize::from(view.level()))
    } else {
        (Tree::new(&model), 4)
    };
    let zoom = ZoomLayout::new(&tree);
    let levels: Vec<_> = LEVELS
        .into_iter()
        .take(depth)
        .map(|level| {
            // Compact each level independently so a large code layout doesn't shrink the overview.
            let expanded = tree.expanded_for_level(level.level);
            let compact = layout(&tree, &expanded);
            let projection = project_map(&tree, compact.clone(), &expanded, None);
            let mut edges = Vec::new();
            let mut routes = Vec::new();
            let label = |id: &str| tree.node(id).map(|e| e.name()).unwrap_or_default();
            for route in projection.routes {
                let edge = route.edge;
                edges.push(arrow(&edge,route.geometry.map(|g|g.curve.svg_path())));
                routes.push(json!({"from":label(&edge.from), "to":label(&edge.to), "meta":text::route_meta(&tree, &edge, Lang::En)}));
            }
            let map = json!({
                "width":compact.width, "height":compact.height,
                "boxes":scene_boxes(&tree, projection.layout.boxes, Lang::En),
                "edges":edges, "routes":routes,
                "flows":model.flows.iter().map(|f| &f.name).collect::<Vec<_>>(),
            });
            let mut state = MapView {
                expanded: expanded.iter().cloned().collect(),
                ..Default::default()
            };
            // Route indices stay stable across flow selections at one level.
            let flows: Vec<_> = model
                .flows
                .iter()
                .map(|flow| {
                    state.flow = Some(flow.id.clone());
                    let selected = view(&tree, &zoom, &state, Lang::En);
                    let projected = project_map(&tree, compact.clone(), &expanded, Some(&flow.id));
                    json!({"detail": selected.flow, "badges": projected.badges})
                })
                .collect();
            json!({"map": map, "flows": flows})
        })
        .collect();
    let decisions: Vec<_> = model
        .architecture
        .decisions
        .values()
        .filter(|decision| decision.affects.iter().all(|path| tree.node(path).is_some()))
        .collect();
    let proofs: std::collections::BTreeMap<_, _> = model
        .elements
        .iter()
        .filter_map(|e| e.base().verify.as_ref().map(|v| (e.id(), &v.lean)))
        .collect();
    Ok(json!({"title": name, "proofs": proofs, "view": named, "levels": levels, "decisions": decisions}))
}

fn arrow(edge: &LiftedEdge, path: Option<String>) -> Value {
    json!({"path":path,"structural":edge.structural,"directions":edge.data.iter().map(|d|d.dir).collect::<Vec<_>>()})
}

fn deployment(model: &Model, name: &str, id: &str) -> Result<Value, String> {
    let map = DeploymentMap::new(model, id).ok_or_else(|| format!("unknown environment `{id}`"))?;
    let levels = (0..=map.max_depth())
        .map(|depth| {
            let projection = map.project(&map.expanded_for_depth(depth), Lang::En);
            let labels: HashMap<_, _> = projection
                .boxes
                .iter()
                .map(|b| (b.scene.rect.id.as_str(), b.scene.text.as_str()))
                .collect();
            let mut edges = Vec::new();
            let mut routes = Vec::new();
            for route in projection.routes {
                let edge = route.edge;
                edges.push(arrow(&edge, Some(route.path)));
                routes.push(json!({
                    "from":labels[edge.from.as_str()],"to":labels[edge.to.as_str()],
                    "fromId":edge.from,"toId":edge.to,"sources":edge.sources,"meta":route.meta
                }));
            }
            json!({"map":{"width":projection.width,"height":projection.height,
            "boxes":projection.boxes,"edges":edges,"routes":routes,"flows":[]},"flows":[]})
        })
        .collect::<Vec<_>>();
    Ok(
        json!({"title": name,"environment":id,"environmentName":map.environment.name,
        "levels":levels,"proofs":{},"decisions":[]}),
    )
}

fn restrict(model: &mut Model, paths: Vec<String>) {
    let keep: HashSet<_> = paths.into_iter().collect();
    model.elements.retain(|e| keep.contains(e.id()));
    model
        .relations
        .retain(|r| keep.contains(r.from.as_str()) && keep.contains(r.to.as_str()));
    let relations: HashSet<_> = model.relations.iter().map(|r| &r.id).collect();
    model
        .flows
        .retain(|f| f.all_steps().iter().all(|s| relations.contains(&s.relation)));
}

fn page(data: &Value, live: &str) -> String {
    // Raw-text script elements terminate on </script>, even inside JSON strings.
    let json = data.to_string().replace('<', "\\u003c");
    include_str!("render/page.html")
        .replace("<!--live-->", live)
        .replacen("<!--data-->", &json, 1)
}
