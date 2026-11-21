//! Bentuk garis panah di peta: lurus, melengkung menghindari kotak, loop rekursi,
//! atau masuk dari samping ke baris kartu class diagram.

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

/// Garis dari titik pertama ke titik terakhir; titik di antaranya adalah kontrol Bezier.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Curve {
    Line(Pt, Pt),
    Quad(Pt, Pt, Pt),
    Cubic(Pt, Pt, Pt, Pt),
}

impl Curve {
    pub fn start(&self) -> Pt {
        match *self {
            Curve::Line(p, _) | Curve::Quad(p, _, _) | Curve::Cubic(p, _, _, _) => p,
        }
    }

    pub fn end(&self) -> Pt {
        match *self {
            Curve::Line(_, q) | Curve::Quad(_, _, q) | Curve::Cubic(_, _, _, q) => q,
        }
    }

    /// Arah garis saat tiba di ujungnya (vektor satuan), untuk kepala panah.
    pub fn end_direction(&self) -> (f32, f32) {
        let (from, to) = match *self {
            Curve::Line(p, q) => (p, q),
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
    /// Titik tengah garis, tempat nomor langkah flow.
    pub mid: Pt,
}

fn center(b: &MapBox) -> Pt {
    pt(b.x + b.w / 2.0, b.y + b.h / 2.0)
}

/// Apakah ruas p→q memotong kotak (Liang-Barsky, kotak sedikit diciutkan).
fn crosses(p: Pt, q: Pt, b: &MapBox) -> bool {
    let m = 2.0;
    let (dx, dy) = (q.x - p.x, q.y - p.y);
    let (mut t0, mut t1) = (0.0_f32, 1.0_f32);
    let edges = [
        (-dx, p.x - (b.x + m)),
        (dx, b.x + b.w - m - p.x),
        (-dy, p.y - (b.y + m)),
        (dy, b.y + b.h - m - p.y),
    ];
    for (pp, qq) in edges {
        if pp == 0.0 {
            if qq < 0.0 {
                return false;
            }
            continue;
        }
        let r = qq / pp;
        if pp < 0.0 {
            t0 = t0.max(r);
        } else {
            t1 = t1.min(r);
        }
        if t0 > t1 {
            return false;
        }
    }
    true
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

fn cubic(p: Pt, c1: Pt, c2: Pt, q: Pt, mid: Pt) -> Geometry {
    Geometry {
        curve: Curve::Cubic(p, c1, c2, q),
        mid,
    }
}

/// Ujung garis di kotak `b` menuju `other`. Baris kartu dimasuki dari samping; `side` arahnya.
fn end(b: &MapBox, other: &MapBox) -> (Pt, f32) {
    let oc = center(other);
    if b.member.is_none() {
        return (border_point(b, oc), 0.0);
    }
    let left = oc.x < b.x + b.w / 2.0;
    (
        pt(if left { b.x } else { b.x + b.w }, b.y + b.h / 2.0),
        if left { -1.0 } else { 1.0 },
    )
}

/// Bentuk garis untuk satu panah dari `a` ke `b`. `obstacles` adalah kotak solid yang dihindari.
pub fn geometry(a: &MapBox, b: &MapBox, obstacles: &[&MapBox]) -> Geometry {
    if a.id == b.id {
        // Rekursi. Baris kartu: loop di sisi kanan; kotak biasa: dari atas kembali ke kanan.
        if a.member.is_some() {
            let x = a.x + a.w;
            return cubic(
                pt(x, a.y + 5.0),
                pt(x + 30.0, a.y - 8.0),
                pt(x + 30.0, a.y + a.h + 8.0),
                pt(x, a.y + a.h - 5.0),
                pt(x + 23.0, a.y + a.h / 2.0),
            );
        }
        let x1 = a.x + a.w - 34.0;
        let x2 = a.x + a.w;
        let y2 = a.y + 18.0;
        return cubic(
            pt(x1, a.y),
            pt(x1, a.y - 26.0),
            pt(x2 + 26.0, y2),
            pt(x2, y2),
            pt(x2 + 4.0, a.y - 6.0),
        );
    }
    if a.member.is_some() && a.member == b.member {
        // Dua baris di kartu yang sama: garis lurus akan tertutup baris di antaranya.
        let x = a.x + a.w;
        let y1 = a.y + a.h / 2.0;
        let y2 = b.y + b.h / 2.0;
        let bulge = 26.0 + ((y2 - y1).abs() / 4.0).min(30.0);
        return cubic(
            pt(x, y1),
            pt(x + bulge, y1),
            pt(x + bulge, y2),
            pt(x, y2),
            pt(x + bulge * 0.75, (y1 + y2) / 2.0),
        );
    }
    if a.member.is_some() || b.member.is_some() {
        // Baris kartu dimasuki dari samping supaya garis tidak lewat di bawah baris lain.
        let (p, pd) = end(a, b);
        let (q, qd) = end(b, a);
        let reach = 40.0;
        let control = |from: Pt, side: f32, to: Pt| {
            if side != 0.0 {
                pt(from.x + side * reach, from.y)
            } else {
                pt(from.x + (to.x - from.x) * 0.3, from.y + (to.y - from.y) * 0.3)
            }
        };
        let c1 = control(p, pd, q);
        let c2 = control(q, qd, p);
        // Titik tengah kurva Bezier kubik (t = 0.5).
        let mid = pt(
            (p.x + 3.0 * c1.x + 3.0 * c2.x + q.x) / 8.0,
            (p.y + 3.0 * c1.y + 3.0 * c2.y + q.y) / 8.0,
        );
        return cubic(p, c1, c2, q, mid);
    }
    let ca = center(a);
    let cb = center(b);
    let hits: Vec<&&MapBox> = obstacles
        .iter()
        .filter(|o| o.id != a.id && o.id != b.id && crosses(ca, cb, o))
        .collect();
    if !hits.is_empty() {
        // Melengkung ke bawah (atau ke kanan untuk garis tegak) sejauh yang perlu untuk melewati kotak.
        let len = (cb.x - ca.x).hypot(cb.y - ca.y);
        let mut nx = -(cb.y - ca.y) / len;
        let mut ny = (cb.x - ca.x) / len;
        if ny < 0.0 || (ny == 0.0 && nx < 0.0) {
            nx = -nx;
            ny = -ny;
        }
        let clearance = hits
            .iter()
            .map(|o| {
                let c = center(o);
                let side = (c.x - ca.x) * nx + (c.y - ca.y) * ny;
                side + nx.abs() * (o.w / 2.0) + ny.abs() * (o.h / 2.0) + 14.0
            })
            .fold(f32::NEG_INFINITY, f32::max);
        let c = pt(
            (ca.x + cb.x) / 2.0 + nx * clearance * 2.0,
            (ca.y + cb.y) / 2.0 + ny * clearance * 2.0,
        );
        let p1 = border_point(a, c);
        let p2 = border_point(b, c);
        return Geometry {
            curve: Curve::Quad(p1, c, p2),
            mid: pt((p1.x + 2.0 * c.x + p2.x) / 4.0, (p1.y + 2.0 * c.y + p2.y) / 4.0),
        };
    }
    let p1 = border_point(a, cb);
    let p2 = border_point(b, ca);
    Geometry {
        curve: Curve::Line(p1, p2),
        mid: pt((p1.x + p2.x) / 2.0, (p1.y + p2.y) / 2.0),
    }
}
