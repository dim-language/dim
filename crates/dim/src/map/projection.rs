//! The visible routes, their geometry, and flow steps for a given layout and frontier.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::map::{FlowStep, Geometry, Layout, LiftedEdge, MapBox, Pt, Tree, geometry};

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectedRoute {
    pub edge: LiftedEdge,
    pub geometry: Option<Geometry>,
    pub in_flow: bool,
}

/// A numbered badge placed alongside a lifted flow route.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Badge {
    pub route: usize,
    pub at: Pt,
    pub width: f32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapProjection {
    pub layout: Layout,
    pub routes: Vec<ProjectedRoute>,
    pub flow_steps: Vec<FlowStep>,
    pub hidden_steps: usize,
    pub badges: Vec<Badge>,
}

pub fn project_map(tree: &Tree, layout: Layout, expanded: &HashSet<String>, flow: Option<&str>) -> MapProjection {
    let by_id: HashMap<&str, &MapBox> = layout.boxes.iter().map(|b| (b.id.as_str(), b)).collect();
    let obstacles: Vec<&MapBox> = layout
        .boxes
        .iter()
        .filter(|b| !b.region && !b.card && b.member.is_none())
        .collect();
    let lifted = tree.lift_edges(expanded);
    let flow = flow.and_then(|id| tree.flow(id));
    let flow_steps = flow.map(|f| tree.lift_flow(f, &lifted)).unwrap_or_default();
    let hidden_steps = flow.map_or(0, |f| {
        f.steps.len() - flow_steps.iter().map(|s| s.steps.len()).sum::<usize>()
    });
    let mut numbers = vec![Vec::new(); lifted.len()];
    let mut flow_routes = Vec::new();
    for (i, step) in flow_steps.iter().enumerate() {
        let list = &mut numbers[step.route];
        if list.is_empty() {
            flow_routes.push(step.route);
        }
        list.push(i + 1);
    }
    let routes: Vec<_> = lifted
        .into_iter()
        .enumerate()
        .map(|(i, edge)| {
            let ends = by_id.get(edge.from.as_str()).zip(by_id.get(edge.to.as_str()));
            ProjectedRoute {
                geometry: ends.map(|(a, b)| geometry(a, b, &obstacles)),
                edge,
                in_flow: !numbers[i].is_empty(),
            }
        })
        .collect();
    let badges = place_badges(&routes, flow_routes, &numbers);

    MapProjection {
        layout,
        routes,
        flow_steps,
        hidden_steps,
        badges,
    }
}

fn place_badges(routes: &[ProjectedRoute], flow_routes: Vec<usize>, numbers: &[Vec<usize>]) -> Vec<Badge> {
    let mut badges: Vec<Badge> = Vec::new();
    for route in flow_routes {
        let Some(geometry) = routes[route].geometry else {
            continue;
        };
        let text = numbers[route]
            .iter()
            .map(usize::to_string)
            .collect::<Vec<_>>()
            .join(",");
        let width = 12.0 + text.len() as f32 * 7.0;
        let mut at = geometry.mid;
        while badges
            .iter()
            .any(|p| (p.at.x - at.x).abs() < (p.width + width) / 2.0 + 2.0 && (p.at.y - at.y).abs() < 22.0)
        {
            at.y += 22.0;
        }
        badges.push(Badge { route, at, width, text });
    }
    badges
}
