//! Pandangan ke peta: geser dan perbesar. Koordinat layar = koordinat peta × zoom + geseran.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub x: f32,
    pub y: f32,
    pub zoom: f32,
}

/// Bagian jendela yang tertutup panel, supaya "pas ke layar" tidak menaruh peta di bawahnya.
#[derive(Debug, Clone, Copy, Default)]
pub struct Insets {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

pub const MIN_ZOOM: f32 = 0.1;
pub const MAX_ZOOM: f32 = 4.0;
/// Pas ke layar tidak memperbesar melebihi ini, supaya peta kecil tidak jadi raksasa.
const FIT_MAX_ZOOM: f32 = 1.25;

impl Default for Camera {
    fn default() -> Self {
        Camera {
            x: 0.0,
            y: 0.0,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// Seluruh peta terlihat dan berada di tengah area yang tidak tertutup panel.
    pub fn fit(map: (f32, f32), view: (f32, f32), insets: Insets) -> Camera {
        let free_w = (view.0 - insets.left - insets.right).max(1.0);
        let free_h = (view.1 - insets.top - insets.bottom).max(1.0);
        let zoom = (free_w / map.0.max(1.0))
            .min(free_h / map.1.max(1.0))
            .clamp(MIN_ZOOM, FIT_MAX_ZOOM);
        Camera {
            x: insets.left + (free_w - map.0 * zoom) / 2.0,
            y: insets.top + (free_h - map.1 * zoom) / 2.0,
            zoom,
        }
    }

    /// Perbesar dengan `factor`, menjaga titik layar `anchor` tetap menunjuk titik peta yang sama.
    pub fn zoom_at(&mut self, factor: f32, anchor: (f32, f32)) {
        let zoom = (self.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
        let k = zoom / self.zoom;
        self.x = anchor.0 - (anchor.0 - self.x) * k;
        self.y = anchor.1 - (anchor.1 - self.y) * k;
        self.zoom = zoom;
    }

    pub fn pan(&mut self, dx: f32, dy: f32) {
        self.x += dx;
        self.y += dy;
    }

    pub fn to_map(self, screen: (f32, f32)) -> (f32, f32) {
        ((screen.0 - self.x) / self.zoom, (screen.1 - self.y) / self.zoom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_centers_the_map_in_the_free_area() {
        let insets = Insets {
            top: 100.0,
            right: 300.0,
            ..Insets::default()
        };
        let c = Camera::fit((2000.0, 500.0), (1300.0, 700.0), insets);
        assert_eq!(c.zoom, 0.5);
        assert_eq!(c.x, 0.0);
        assert_eq!(c.y, 100.0 + (600.0 - 250.0) / 2.0);
    }

    #[test]
    fn fit_does_not_blow_up_small_maps() {
        let c = Camera::fit((168.0, 64.0), (1600.0, 1000.0), Insets::default());
        assert_eq!(c.zoom, FIT_MAX_ZOOM);
    }

    #[test]
    fn zoom_keeps_the_anchor_in_place_and_stays_in_range() {
        let mut c = Camera {
            x: 40.0,
            y: -20.0,
            zoom: 1.0,
        };
        let anchor = (300.0, 200.0);
        let before = c.to_map(anchor);
        c.zoom_at(1.7, anchor);
        let after = c.to_map(anchor);
        assert!((before.0 - after.0).abs() < 0.01 && (before.1 - after.1).abs() < 0.01);
        c.zoom_at(1000.0, anchor);
        assert_eq!(c.zoom, MAX_ZOOM);
        c.zoom_at(0.00001, anchor);
        assert_eq!(c.zoom, MIN_ZOOM);
    }
}
