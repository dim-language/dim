//! Garis ortogonal di peta, termasuk loop dan sambungan ke baris kartu.

use serde::Serialize;

use crate::map::layout::MapBox;

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pt {
    pub x: f32,
    pub y: f32,
}

const fn pt(x: f32, y: f32) -> Pt {
    Pt { x, y }
}

/// Garis dari titik pertama ke titik terakhir; Elbow dan Detour menyimpan titik belok.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Line(Pt, Pt),
    Elbow(Pt, Pt, Pt, Pt),
    Detour(Pt, Pt, Pt, Pt, Pt, Pt),
    Quad(Pt, Pt, Pt),
    Cubic(Pt, Pt, Pt, Pt),
}

impl Curve {
    pub fn start(&self) -> Pt {
        match *self {
            Curve::Elbow(p, ..)
            | Curve::Detour(p, ..)
            | Curve::Line(p, _)
            | Curve::Quad(p, _, _)
            | Curve::Cubic(p, _, _, _) => p,
        }
    }

    pub fn end(&self) -> Pt {
        match *self {
            Curve::Elbow(.., q)
            | Curve::Detour(.., q)
            | Curve::Line(_, q)
            | Curve::Quad(_, _, q)
            | Curve::Cubic(_, _, _, q) => q,
        }
    }

    /// Arah garis saat tiba di ujungnya (vektor satuan), untuk kepala panah.
    pub fn end_direction(&self) -> (f32, f32) {
        let (from, to) = match *self {
            Curve::Elbow(.., p, q) | Curve::Detour(.., p, q) | Curve::Line(p, q) => (p, q),
            Curve::Quad(p, c, q) => (if c == q { p } else { c }, q),
            Curve::Cubic(p, c1, c2, q) => (
                if c2 != q {
                    c2
                } else if c1 != q {
                    c1
                } else {
                    p
                },
                q,
            ),
        };
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let len = dx.hypot(dy);
        if len == 0.0 { (1.0, 0.0) } else { (dx / len, dy / len) }
    }

    pub fn svg_path(&self) -> String {
        let point = |p: Pt| format!("{:.1} {:.1}", p.x, p.y);
        match *self {
            Curve::Line(p, q) => format!("M{} L{}", point(p), point(q)),
            Curve::Elbow(p, a, b, q) => format!("M{} L{} L{} L{}", point(p), point(a), point(b), point(q)),
            Curve::Detour(p, a, b, c, d, q) => format!(
                "M{} L{} L{} L{} L{} L{}",
                point(p),
                point(a),
                point(b),
                point(c),
                point(d),
                point(q)
            ),
            Curve::Quad(p, c, q) => format!("M{} Q{} {}", point(p), point(c), point(q)),
            Curve::Cubic(p, a, b, q) => format!("M{} C{} {} {}", point(p), point(a), point(b), point(q)),
        }
    }

    /// An arrowhead sized in screen pixels, given screen pixels per map unit.
    pub fn svg_head(&self, zoom: f32) -> String {
        let q = self.end();
        let (dx, dy) = self.end_direction();
        let (len, half) = (8.0 / zoom, 4.0 / zoom);
        let (bx, by) = (q.x - dx * len, q.y - dy * len);
        let (px, py) = (-dy * half, dx * half);
        format!(
            "M{:.1} {:.1} L{:.1} {:.1} L{:.1} {:.1} Z",
            q.x,
            q.y,
            bx + px,
            by + py,
            bx - px,
            by - py
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub curve: Curve,
    /// Posisi label, mula-mula di tengah ruas terpanjang.
    pub mid: Pt,
}

fn center(b: &MapBox) -> Pt {
    pt(b.x + b.w / 2.0, b.y + b.h / 2.0)
}

/// Titik di tepi kotak pada garis dari pusat kotak menuju `target`.
pub fn border_point(b: &MapBox, target: Pt) -> Pt {
    let c = center(b);
    let (dx, dy) = (target.x - c.x, target.y - c.y);
    if dx == 0.0 && dy == 0.0 {
        return c;
    }
    let sx = if dx == 0.0 { f32::INFINITY } else { b.w / 2.0 / dx.abs() };
    let sy = if dy == 0.0 { f32::INFINITY } else { b.h / 2.0 / dy.abs() };
    let s = sx.min(sy);
    pt(c.x + dx * s, c.y + dy * s)
}

fn midpoint(p: Pt, q: Pt) -> Pt {
    pt((p.x + q.x) / 2., (p.y + q.y) / 2.)
}

fn crosses(p: Pt, q: Pt, b: &MapBox) -> bool {
    p.x.max(q.x) > b.x && p.x.min(q.x) < b.x + b.w && p.y.max(q.y) > b.y && p.y.min(q.y) < b.y + b.h
}

/// Compare horizontal and vertical channels in map units. Prefer a clear route,
/// then short paths with few turns. Ties retain the first channel.
pub fn geometry(a: &MapBox, b: &MapBox, obstacles: &[&MapBox]) -> Geometry {
    with_ports(a, b, obstacles, &[])
}

/// Prefer unused ports when multiple routes converge on a placement.
pub(super) fn with_ports(a: &MapBox, b: &MapBox, obstacles: &[&MapBox], occupied: &[Pt]) -> Geometry {
    const GAP: f32 = 12.;
    let ca = center(a);
    let cb = center(b);
    if a.id == b.id || ca == cb {
        let x = a.x + a.w;
        let dy = (a.h / 4.).min(12.);
        let p = pt(x, ca.y - dy);
        let q = pt(x, ca.y + dy);
        return Geometry {
            curve: Curve::Elbow(p, pt(x + GAP, p.y), pt(x + GAP, q.y), q),
            mid: pt(x + GAP, ca.y),
        };
    }
    let mut best = None;
    let mut score = (usize::MAX, f32::INFINITY);
    let mut consider = |points: &[Pt]| {
        let mut cost = (points.len() - 2) as f32 * 16.;
        for port in [points[0], points[points.len() - 1]] {
            if occupied.contains(&port) {
                cost += 128.;
            }
        }
        let mut hits = 0;
        let mut longest = 0.;
        let mut mid = ca;
        for pair in points.windows(2) {
            let (p, q) = (pair[0], pair[1]);
            if p == q || crosses(p, q, a) || crosses(p, q, b) {
                return false;
            }
            let length = (p.x - q.x).abs() + (p.y - q.y).abs();
            cost += length;
            if length > longest {
                longest = length;
                mid = midpoint(p, q);
            }
            hits += obstacles.iter().filter(|o| crosses(p, q, o)).count();
        }
        if (hits, cost) < score {
            score = (hits, cost);
            let curve = match *points {
                [p, q] => Curve::Line(p, q),
                [p, u, v, q] => Curve::Elbow(p, u, v, q),
                [p, u, v, w, z, q] => Curve::Detour(p, u, v, w, z, q),
                _ => unreachable!(),
            };
            best = Some(Geometry { curve, mid });
        }
        hits == 0
    };
    let mut clear = false;

    // Transpose the coordinates to reuse the same channel search on both axes.
    for vertical in [false, true] {
        if vertical && (a.member.is_some() || b.member.is_some()) {
            continue;
        }
        let xy = |x, y| if vertical { pt(y, x) } else { pt(x, y) };
        let bounds = |r: &MapBox| {
            let lo = xy(r.x, r.y);
            let hi = xy(r.x + r.w, r.y + r.h);
            (lo.x, hi.x, (lo.y + hi.y) / 2.)
        };
        let (al, ar, ay) = bounds(a);
        let (bl, br, by) = bounds(b);
        let left = al.min(bl) - GAP;
        let right = ar.max(br) + GAP;
        if ar < bl || br < al {
            let (x1, x2) = if ar < bl { (ar, bl) } else { (al, br) };
            let (p, q) = (xy(x1, ay), xy(x2, by));
            if ay == by {
                clear |= consider(&[p, q]);
            } else {
                let x = (x1 + x2) / 2.;
                clear |= consider(&[p, xy(x, ay), xy(x, by), q]);
            }
        }
        if ay != by {
            for (x, x1, x2) in [(right, ar, br), (left, al, bl)] {
                clear |= consider(&[xy(x1, ay), xy(x, ay), xy(x, by), xy(x2, by)]);
            }
        }
    }

    // Side ports can reach a clear horizontal lane even when the two
    // endpoints are in different rows of cards or behind other boxes.
    if !clear {
        let ax = if ca.x <= cb.x { a.x + a.w } else { a.x };
        let bx = if ca.x <= cb.x { b.x } else { b.x + b.w };
        let dx = if ca.x <= cb.x { GAP } else { -GAP };
        let (p, q) = (pt(ax, ca.y), pt(bx, cb.y));
        let (u, z) = (pt(ax + dx, p.y), pt(bx - dx, q.y));
        for o in obstacles.iter().copied().chain([a, b]) {
            for y in [o.y + o.h + GAP, o.y - GAP] {
                consider(&[p, u, pt(u.x, y), pt(z.x, y), z, q]);
            }
        }
    }
    best.unwrap_or_else(|| {
        // Overlapping boxes can leave no exposed port on the facing sides.
        let x = (a.x + a.w).max(b.x + b.w) + GAP;
        let p = pt(a.x + a.w, ca.y);
        let q = pt(b.x + b.w, cb.y);
        if p.y == q.y {
            Geometry {
                curve: Curve::Line(p, q),
                mid: midpoint(p, q),
            }
        } else {
            Geometry {
                curve: Curve::Elbow(p, pt(x, p.y), pt(x, q.y), q),
                mid: pt(x, (p.y + q.y) / 2.),
            }
        }
    })
}
