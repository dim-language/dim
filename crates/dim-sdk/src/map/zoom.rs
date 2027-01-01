//! Fixed map positions with detail that opens and closes as the camera scale changes.

use std::collections::{HashMap, HashSet};

use crate::map::{Layout, MapBox, Tree, layout};

const AREA_PER_CHILD: f32 = 22_400.0;
const MIN_CHILD: f32 = 72.0;
const HOLD: f32 = 0.85;
// Members open when their rows are readable at around 24 screen pixels tall.
const ROW_AS_WIDTH: f32 = 3.0;

struct Threshold {
    area: f32,
    width: f32,
}

/// The fully open geometry and the scale thresholds for projecting it.
pub struct ZoomLayout {
    full: Layout,
    indices: HashMap<String, usize>,
    thresholds: HashMap<String, Threshold>,
}

impl ZoomLayout {
    pub fn new(tree: &Tree) -> Self {
        Self::from_layout(layout(tree, &tree.expanded_for_level(4)), |id| {
            tree.node(id).and_then(|n| n.parent())
        })
    }

    /// Reserve a lane for interactive route labels in the fixed layout.
    /// Round 24 screen pixels up to the next grid line at the initial scale.
    pub fn with_label_targets(tree: &Tree, initial_scale: f32) -> Self {
        let scale = if initial_scale.is_finite() {
            initial_scale.clamp(0.1, 1.)
        } else {
            1.
        };
        let gap = (24. / scale / 8.).ceil() * 8.;
        let full = super::layout::spaced_layout(tree, &tree.expanded_for_level(4), gap);
        Self::with_targets(full, |id| tree.node(id).and_then(|n| n.parent()))
    }

    pub(super) fn with_targets<'a>(full: Layout, parent: impl Fn(&str) -> Option<&'a str>) -> Self {
        let mut camera = Self::from_layout(full, parent);
        // Keep 24 px for the clickable heading even during zoom-out hysteresis.
        for threshold in camera.thresholds.values_mut() {
            threshold.width = threshold
                .width
                .max(24. / (super::layout::HEADER + super::layout::PAD) / HOLD);
        }
        camera
    }

    fn from_layout<'a>(full: Layout, parent: impl Fn(&str) -> Option<&'a str>) -> Self {
        let indices: HashMap<_, _> = full
            .boxes
            .iter()
            .enumerate()
            .map(|(index, rect)| (rect.id.clone(), index))
            .collect();
        // Isi tiap kotak di layout penuh: anak, atau baris kartu (termasuk field yang bukan elemen).
        let mut inner: HashMap<&str, Vec<&MapBox>> = HashMap::new();
        for rect in &full.boxes {
            let owner = rect.member.as_deref().or_else(|| parent(&rect.id));
            if let Some(owner) = owner {
                inner.entry(owner).or_default().push(rect);
            }
        }
        let thresholds = full
            .boxes
            .iter()
            .filter_map(|rect| {
                let children = inner.get(rect.id.as_str())?;
                let narrowest = children
                    .iter()
                    .map(|child| {
                        if child.member.is_some() {
                            child.h * ROW_AS_WIDTH
                        } else {
                            child.w
                        }
                    })
                    .reduce(f32::min)?;
                Some((
                    rect.id.clone(),
                    Threshold {
                        area: AREA_PER_CHILD * children.len() as f32 / (rect.w * rect.h),
                        width: MIN_CHILD / narrowest,
                    },
                ))
            })
            .collect();
        Self {
            full,
            indices,
            thresholds,
        }
    }

    pub fn full(&self) -> &Layout {
        &self.full
    }

    pub fn box_of(&self, id: &str) -> Option<&MapBox> {
        self.indices.get(id).map(|&i| &self.full.boxes[i])
    }

    pub fn opening_scale(&self, id: &str) -> f32 {
        self.thresholds.get(id).map_or(0.0, |t| {
            let scale = t.area.sqrt().max(t.width);
            if scale * scale < t.area { scale.next_up() } else { scale }
        })
    }

    /// Minimum scale that reveals an element by opening all of its ancestors.
    pub fn reveal_scale(&self, tree: &Tree, id: &str) -> f32 {
        let mut scale: f32 = 0.0;
        let mut next = tree.node(id).and_then(|n| n.parent());
        while let Some(id) = next {
            scale = scale.max(self.opening_scale(id));
            next = tree.node(id).and_then(|n| n.parent());
        }
        scale
    }

    /// Expand when each child has enough screen area and width. A lower closing threshold
    /// prevents flicker during a slow pinch near the boundary.
    pub fn expanded(&self, tree: &Tree, scale: f32, previous: &HashSet<String>) -> HashSet<String> {
        self.expand(tree, tree.children(None), scale, previous)
    }

    pub(super) fn expand(
        &self,
        tree: &dyn super::layout::Hierarchy,
        roots: &[&str],
        scale: f32,
        previous: &HashSet<String>,
    ) -> HashSet<String> {
        if !scale.is_finite() || scale <= 0.0 {
            return HashSet::new();
        }
        fn visit(
            zoom: &ZoomLayout,
            tree: &dyn super::layout::Hierarchy,
            id: &str,
            scale: f32,
            previous: &HashSet<String>,
            expanded: &mut HashSet<String>,
        ) {
            let Some(threshold) = zoom.thresholds.get(id) else {
                return;
            };
            let hold = if previous.contains(id) { HOLD } else { 1.0 };
            if scale * scale < threshold.area * hold || scale < threshold.width * hold {
                return;
            }
            expanded.insert(id.to_string());
            for child in tree.kids(id) {
                visit(zoom, tree, child, scale, previous, expanded);
            }
        }

        let mut expanded = HashSet::new();
        for id in roots {
            visit(self, tree, id, scale, previous, &mut expanded);
        }
        expanded
    }

    /// Keep the full map dimensions and coordinates even when a region is collapsed.
    pub fn project(&self, tree: &Tree, expanded: &HashSet<String>) -> Layout {
        let boxes = self
            .full
            .boxes
            .iter()
            .filter_map(|rect| {
                // Baris field tampil selama kartunya terlihat dan terbuka.
                if rect.field.is_some() {
                    let card = rect.member.as_deref()?;
                    return (tree.visible(expanded, card) == card && expanded.contains(card)).then(|| rect.clone());
                }
                let node = tree.node(&rect.id)?;
                if tree.visible(expanded, node.id()) != node.id() {
                    return None;
                }
                let mut rect = rect.clone();
                if !expanded.contains(&rect.id) {
                    rect.region = false;
                    rect.card = false;
                }
                Some(rect)
            })
            .collect();

        Layout {
            width: self.full.width,
            height: self.full.height,
            boxes,
        }
    }
}
