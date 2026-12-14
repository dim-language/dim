//! The visible routes, their geometry, and flow steps for a given layout and frontier.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::i18n::Lang;
use crate::map::text;
use crate::map::tree::{LiftedItem, lifted_steps};
use crate::map::{Geometry, Layout, LiftedEdge, MapBox, Pt, Tree, geometry};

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
    /// Isi flow yang disorot di level ini, dengan cabangnya.
    pub flow: Vec<LiftedItem>,
    /// Jumlah step asli yang tidak tampil karena relasinya internal di level ini.
    pub hidden_steps: usize,
    pub badges: Vec<Badge>,
}

pub fn project_map(tree: &Tree, layout: Layout, expanded: &HashSet<String>, flow: Option<&str>) -> MapProjection {
    project_map_at_zoom(tree, layout, expanded, flow, 1.)
}

/// Labels have fixed screen-space type. Reserve their footprint in map units
/// without changing box coordinates or connector paths.
pub fn project_map_at_zoom(
    tree: &Tree,
    layout: Layout,
    expanded: &HashSet<String>,
    flow: Option<&str>,
    zoom: f32,
) -> MapProjection {
    let unit = 1. / zoom.clamp(0.02, 16.);
    let by_id: HashMap<&str, &MapBox> = layout.boxes.iter().map(|b| (b.id.as_str(), b)).collect();
    let obstacles: Vec<&MapBox> = layout
        .boxes
        .iter()
        .filter(|b| !b.region && b.member.is_none())
        .collect();
    let lifted = tree.lift_edges(expanded);
    let flow = flow.and_then(|id| tree.flow(id));
    let items = flow.map(|f| tree.lift_flow(f, &lifted)).unwrap_or_default();
    let steps = lifted_steps(&items);
    let hidden_steps = flow.map_or(0, |f| {
        f.all_steps().len() - steps.iter().map(|s| s.parts.len()).sum::<usize>()
    });
    let mut numbers: Vec<Vec<&str>> = vec![Vec::new(); lifted.len()];
    let mut flow_routes = Vec::new();
    for step in &steps {
        let list = &mut numbers[step.route];
        if list.is_empty() {
            flow_routes.push(step.route);
        }
        list.push(&step.number);
    }
    let mut routes: Vec<_> = lifted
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
    // Reserve the larger translation so switching languages keeps anchors stable.
    let mut occupied = Vec::new();
    let mut badges = Vec::new();
    // Place flow labels first, then reserve space for the remaining labels.
    flow_routes.extend((0..routes.len()).filter(|&i| !routes[i].in_flow));
    for index in flow_routes {
        let route = &mut routes[index];
        let Some(g) = &mut route.geometry else { continue };
        let text = numbers[index].join(",");
        let n = route.edge.sources.len();
        let chars = [Lang::Id, Lang::En]
            .into_iter()
            .filter_map(|lang| {
                if n == 1 {
                    text::route_label(tree, &route.edge, lang)
                } else {
                    Some(text::relations(n, lang))
                }
            })
            .map(|label| label.chars().count())
            .max()
            .unwrap_or(0);
        let badge_width = if text.is_empty() {
            0.
        } else {
            12. + 7. * text.chars().count() as f32
        };
        if chars == 0 && text.is_empty() {
            continue;
        }
        let width = (16. + 6. * chars as f32 + badge_width) * unit;
        let at = label_anchor(g.mid, width, &obstacles, &occupied, unit);
        occupied.push((at, width));
        if route.in_flow {
            badges.push(Badge {
                route: index,
                at,
                width: badge_width,
                text,
            });
        } else {
            g.mid = at;
        }
    }

    MapProjection {
        layout,
        routes,
        flow: items,
        hidden_steps,
        badges,
    }
}

/// Search near the longest segment. Bound displacement so a crowded label
/// stays associated with its connector even when no position is entirely free.
fn label_anchor(mid: Pt, width: f32, obstacles: &[&MapBox], occupied: &[(Pt, f32)], unit: f32) -> Pt {
    let mut best = mid;
    let mut least = usize::MAX;
    for (dx, dy) in [
        (0., 0.),
        (0., -22.),
        (0., 22.),
        (-24., 0.),
        (24., 0.),
        (0., -44.),
        (0., 44.),
        (-48., 0.),
        (48., 0.),
        (0., -66.),
        (0., 66.),
    ] {
        let at = Pt {
            x: mid.x + dx * unit,
            y: mid.y + dy * unit,
        };
        let labels = occupied
            .iter()
            .filter(|(p, w)| (p.x - at.x).abs() < (w + width) / 2. + 2. * unit && (p.y - at.y).abs() < 22. * unit)
            .count();
        let boxes = obstacles
            .iter()
            .filter(|b| {
                at.x + width / 2. > b.x
                    && at.x - width / 2. < b.x + b.w
                    && at.y + 10. * unit > b.y
                    && at.y - 10. * unit < b.y + b.h
            })
            .count();
        // Crossing a box by a few pixels at its edge is preferable to
        // moving the label onto the content in the center of another box.
        let cost = 8 * labels + boxes.min(1);
        if cost == 0 {
            return at;
        }
        if cost < least {
            least = cost;
            best = at;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_separation_is_measured_in_screen_pixels() {
        let mid = Pt { x: 80., y: 120. };
        for zoom in [0.25, 0.5, 1., 2.] {
            let width = 80. / zoom;
            let at = label_anchor(mid, width, &[], &[(mid, width)], 1. / zoom);
            assert_eq!((mid.y - at.y) * zoom, 22.);
        }
    }

    #[test]
    fn anchors_spread_on_both_sides_of_a_shared_midpoint() {
        let mid = Pt { x: 20., y: 50. };
        let mut occupied = vec![(mid, 80.)];
        let above = label_anchor(mid, 80., &[], &occupied, 1.);
        occupied.push((above, 80.));
        let below = label_anchor(mid, 80., &[], &occupied, 1.);
        assert_eq!((above.y, below.y), (28., 72.));
    }
}
