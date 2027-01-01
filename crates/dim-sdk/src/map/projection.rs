//! The visible routes, their geometry, and flow steps for a given layout and frontier.

use std::collections::{HashMap, HashSet};

use serde::Serialize;

use crate::i18n::Lang;
use crate::map::text;
use crate::map::tree::{LiftedItem, lifted_steps};
use crate::map::{Curve, Geometry, Layout, LiftedEdge, MapBox, Pt, Tree, geometry};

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
        // Below 100% the step number takes precedence over a grouped relation count.
        let width = if zoom < 1. && n > 1 && !text.is_empty() {
            badge_width + 4.
        } else if zoom < 1. && n > 1 {
            12. + 7. * n.to_string().len() as f32
        } else {
            16. + 7. * chars as f32 + badge_width
        }
        .max(24.)
            * unit;
        let at = label_anchor(*g, width, &layout.boxes, &occupied, unit);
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

/// Prefer the midpoint of the longest segment. When a title or another
/// label covers it, try nearby positions on the same connector first.
pub(super) fn label_anchor(g: Geometry, width: f32, obstacles: &[MapBox], occupied: &[(Pt, f32)], unit: f32) -> Pt {
    let mid = g.mid;
    let points: &[Pt] = match g.curve {
        Curve::Line(p, q) => &[p, q],
        Curve::Elbow(p, a, b, q) => &[p, a, b, q],
        Curve::Detour(p, a, b, c, d, q) => &[p, a, b, c, d, q],
        Curve::Quad(..) | Curve::Cubic(..) => &[],
    };
    let on_route = points.windows(2).flat_map(|pair| {
        let (a, b) = (pair[0], pair[1]);
        // Sample long segments densely enough to find a free slot beside a card.
        let steps = (((b.x - a.x).abs() + (b.y - a.y).abs()) / (12. * unit))
            .clamp(8., 64.)
            .ceil();
        (1..steps as usize).map(move |i| {
            let t = i as f32 / steps;
            Pt {
                x: a.x + (b.x - a.x) * t,
                y: a.y + (b.y - a.y) * t,
            }
        })
    });
    let offsets = [
        (0., -26.),
        (0., 26.),
        (-24., 0.),
        (24., 0.),
        (0., -52.),
        (0., 52.),
        (-48., 0.),
        (48., 0.),
        (0., -78.),
        (0., 78.),
    ];
    let nearby = offsets.into_iter().map(|(dx, dy)| Pt {
        x: mid.x + dx * unit,
        y: mid.y + dy * unit,
    });
    // Short detours above or beside a root may have less than half a
    // target of clearance. Slide the label just past the nearest boundary.
    let boundaries = obstacles
        .iter()
        .filter(|b| b.member.is_none())
        .flat_map(|b| {
            let pad = 13. * unit;
            [
                Pt { x: mid.x, y: b.y - pad },
                Pt {
                    x: mid.x,
                    y: b.y + b.h + pad,
                },
                Pt {
                    x: b.x - width / 2. - unit,
                    y: mid.y,
                },
                Pt {
                    x: b.x + b.w + width / 2. + unit,
                    y: mid.y,
                },
            ]
        })
        .filter(|p| (p.x - mid.x).abs().max((p.y - mid.y).abs()) <= 16. * unit);
    let mut best = mid;
    let mut least = f32::INFINITY;
    let along = std::iter::once(mid).chain(on_route).map(|at| (at, true));
    for (at, on_line) in along.chain(nearby.chain(boundaries).map(|at| (at, false))) {
        let distance = (at.x - mid.x).powi(2) + (at.y - mid.y).powi(2);
        if distance > (if on_line { 240. * unit } else { 128. * unit }).powi(2) {
            continue;
        }
        // A label can travel farther along its own line without losing the
        // association. Sideways movement should be small in a narrow gap.
        let penalty = distance / if on_line { 512. } else { 14. };
        if penalty >= least {
            continue;
        }
        let labels = occupied
            .iter()
            .filter(|(p, w)| (p.x - at.x).abs() < (w + width) / 2. + 2. * unit && (p.y - at.y).abs() < 26. * unit)
            .count();
        // An open region can contain connectors, but its title still needs room.
        // Members are already covered by their card. Prefer grazing a border
        // over covering the content when there is no completely clear spot.
        let covered: f32 = obstacles
            .iter()
            .filter(|b| b.member.is_none())
            .map(|b| {
                let h = if b.region {
                    crate::map::layout::HEADER.max(26. * unit)
                } else {
                    b.h.max(20. * unit)
                };
                let dx = (at.x + width / 2.).min(b.x + b.w) - (at.x - width / 2.).max(b.x);
                let dy = (at.y + 12. * unit).min(b.y + h) - (at.y - 12. * unit).max(b.y);
                dx.max(0.) * dy.max(0.)
            })
            .sum();
        let cost = labels as f32 * width * 24. * unit + covered + penalty;
        if cost == 0. {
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

    fn point(mid: Pt) -> Geometry {
        Geometry {
            mid,
            curve: Curve::Line(mid, mid),
        }
    }

    #[test]
    fn labels_avoid_region_titles_but_can_use_empty_space_inside() {
        let region = MapBox {
            id: "web".into(),
            x: 0.,
            y: 0.,
            w: 400.,
            h: 300.,
            region: true,
            depth: 0,
            card: false,
            member: None,
            field: None,
            divider: false,
        };
        let boxes = [region];
        let line = Geometry {
            mid: Pt { x: 24., y: 24. },
            curve: Curve::Line(Pt { x: -120., y: 24. }, Pt { x: 168., y: 24. }),
        };
        let along = label_anchor(line, 20., &boxes, &[], 1.);
        assert_eq!(along.y, line.mid.y);
        assert!(along.x + 10. <= 0.);

        let at = label_anchor(point(Pt { x: 100., y: 24. }), 24., &boxes, &[], 1.);
        assert!(at.y + 12. <= 0. || at.y - 12. >= crate::map::layout::HEADER);
        let mid = Pt { x: 100., y: 90. };
        assert_eq!(label_anchor(point(mid), 24., &boxes, &[], 1.), mid);
    }

    #[test]
    fn a_small_overlap_in_a_narrow_gap_does_not_detach_a_step_from_its_route() {
        let card = |x| MapBox {
            id: String::new(),
            x,
            y: 0.,
            w: 100.,
            h: 100.,
            region: false,
            depth: 0,
            card: false,
            member: None,
            field: None,
            divider: false,
        };
        let mid = Pt { x: 108., y: 50. };
        assert_eq!(label_anchor(point(mid), 22., &[card(0.), card(116.)], &[], 1.), mid);
    }

    #[test]
    fn label_separation_is_measured_in_screen_pixels() {
        let mid = Pt { x: 80., y: 120. };
        for zoom in [0.25, 0.5, 1., 2.] {
            let width = 80. / zoom;
            let at = label_anchor(point(mid), width, &[], &[(mid, width)], 1. / zoom);
            assert_eq!((mid.y - at.y) * zoom, 26.);
        }
    }

    #[test]
    fn anchors_spread_on_both_sides_of_a_shared_midpoint() {
        let mid = Pt { x: 20., y: 50. };
        let mut occupied = vec![(mid, 80.)];
        let above = label_anchor(point(mid), 80., &[], &occupied, 1.);
        occupied.push((above, 80.));
        let below = label_anchor(point(mid), 80., &[], &occupied, 1.);
        assert_eq!((above.y, below.y), (24., 76.));
    }
}
