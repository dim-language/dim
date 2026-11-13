//! Menggambar [`Scene`] ke kanvas: wilayah dan kartu, panah, tempat dan baris kartu, lalu nomor langkah.

use dim_map::geometry::{Curve, Pt};
use dim_map::scene::{Badge, BoxKind, Scene, SceneBox, SceneEdge};
use gpui::{
    App, BorderStyle, Bounds, FontWeight, Hsla, PaintQuad, PathBuilder, Pixels, Point, SharedString, TextAlign,
    TextRun, UnderlineStyle, Window, font, point, px, size,
};

use crate::camera::Camera;
use crate::theme::{FONT_MONO, FONT_UI, Theme};

/// Teks di bawah ukuran ini tidak terbaca, jadi tidak digambar.
const MIN_TEXT: f32 = 4.5;

pub struct Highlight<'a> {
    /// Panah yang sedang ditunjuk atau disematkan. Kalau kosong, panah flow yang menyala.
    pub route: Option<usize>,
    /// Kotak di bawah pointer yang bisa dibuka atau ditutup.
    pub hover: Option<&'a str>,
}

#[derive(Clone, Copy)]
struct Text {
    family: &'static str,
    /// Ukuran dalam satuan peta.
    size: f32,
    weight: FontWeight,
    color: Hsla,
    italic: bool,
    underline: bool,
}

struct Painter<'a> {
    window: &'a mut Window,
    cx: &'a mut App,
    theme: &'a Theme,
    camera: Camera,
    view: Bounds<Pixels>,
}

fn quad(bounds: Bounds<Pixels>, radius: Pixels, fill: Hsla, border: Pixels, color: Hsla, style: BorderStyle) -> PaintQuad {
    PaintQuad::new(bounds)
        .corner_radii(radius)
        .background(fill)
        .border_widths(border)
        .border_color(color)
        .border_style(style)
}

pub fn paint_scene(
    scene: &Scene,
    camera: Camera,
    theme: &Theme,
    highlight: &Highlight,
    view: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let mut p = Painter {
        window,
        cx,
        theme,
        camera,
        view,
    };
    let under = scene
        .boxes
        .partition_point(|b| matches!(b.kind, BoxKind::Region | BoxKind::Card));
    for b in &scene.boxes[..under] {
        p.map_box(b, highlight.hover == Some(b.rect.id.as_str()));
    }
    // Panah yang menyala digambar terakhir supaya tidak tertutup panah lain.
    let hot = |i: usize, e: &SceneEdge| highlight.route.map_or(e.in_flow, |r| r == i);
    for pass in [false, true] {
        for (i, e) in scene.edges.iter().enumerate() {
            if hot(i, e) == pass {
                p.edge(e, pass);
            }
        }
    }
    for b in &scene.boxes[under..] {
        p.map_box(b, highlight.hover == Some(b.rect.id.as_str()));
    }
    for badge in &scene.badges {
        p.badge(badge);
    }
}

impl Painter<'_> {
    fn pt(&self, x: f32, y: f32) -> Point<Pixels> {
        point(
            px(self.camera.x + x * self.camera.zoom),
            px(self.camera.y + y * self.camera.zoom),
        ) + self.view.origin
    }

    fn at(&self, p: Pt) -> Point<Pixels> {
        self.pt(p.x, p.y)
    }

    fn rect(&self, x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        Bounds::new(self.pt(x, y), size(px(w * self.camera.zoom), px(h * self.camera.zoom)))
    }

    /// Sudut dalam piksel layar: ikut skala peta, supaya bentuk kotak tetap sama saat diperbesar.
    fn radius(&self, radius: f32) -> Pixels {
        px(radius * self.camera.zoom)
    }

    /// Lebar garis dalam piksel layar: ikut mengecil saat peta dijauhkan, tapi tidak hilang.
    fn line(&self, width: f32) -> Pixels {
        px((width * self.camera.zoom).clamp(1.0, width * 1.5))
    }

    /// Gambar satu baris teks; yang tidak muat dipotong dengan elipsis. Mengembalikan tinggi baris (satuan peta).
    fn text(&mut self, text: &str, style: Text, x: f32, y: f32, max_width: f32) -> f32 {
        let line_height = style.size * 1.2;
        let font_size = style.size * self.camera.zoom;
        if font_size < MIN_TEXT || text.is_empty() || max_width <= 0.0 {
            return line_height;
        }
        let mut face = font(style.family);
        face.weight = style.weight;
        if style.italic {
            face = face.italic();
        }
        let run = |len: usize| TextRun {
            len,
            font: face.clone(),
            color: style.color,
            background_color: None,
            underline: style.underline.then_some(UnderlineStyle {
                thickness: px(1.0),
                color: Some(style.color),
                wavy: false,
            }),
            strikethrough: None,
            letter_spacing: None,
        };
        let limit = px(max_width * self.camera.zoom);
        let shape = |window: &Window, s: SharedString| {
            let runs = [run(s.len())];
            window.text_system().shape_line(s, px(font_size), &runs)
        };
        let mut line = shape(self.window, SharedString::new(text));
        if line.width() > limit {
            // Tebak panjang yang muat dari lebar rata-rata, lalu kurangi sampai benar-benar muat.
            let chars: Vec<char> = text.chars().collect();
            let ratio = f32::from(limit) / f32::from(line.width());
            let mut keep = ((chars.len() as f32 * ratio) as usize).min(chars.len().saturating_sub(1));
            loop {
                let cut: String = chars[..keep].iter().collect();
                line = shape(self.window, SharedString::new(format!("{}…", cut.trim_end())));
                if line.width() <= limit || keep == 0 {
                    break;
                }
                keep -= 1;
            }
        }
        let origin = self.pt(x, y);
        line.paint(
            origin,
            px(line_height * self.camera.zoom),
            TextAlign::Left,
            None,
            self.window,
            self.cx,
        )
        .ok();
        line_height
    }

    fn visible(&self, b: &SceneBox) -> bool {
        self.rect(b.rect.x, b.rect.y, b.rect.w, b.rect.h).intersects(&self.view)
    }

    fn map_box(&mut self, b: &SceneBox, hovered: bool) {
        if !self.visible(b) {
            return;
        }
        let t = *self.theme;
        let r = &b.rect;
        let bounds = self.rect(r.x, r.y, r.w, r.h);
        let name = Text {
            family: FONT_UI,
            size: 13.0,
            weight: FontWeight::SEMIBOLD,
            color: t.ink,
            italic: false,
            underline: false,
        };
        // Label jenis: lebih kecil dan lebih pudar dari nama.
        let kind = Text {
            size: 11.0,
            weight: FontWeight::NORMAL,
            color: t.muted,
            ..name
        };
        let detail = Text {
            family: FONT_MONO,
            size: 10.5,
            weight: FontWeight::NORMAL,
            color: t.muted,
            ..name
        };
        // Margin isi kotak: 16 untuk tempat dan wilayah, 12 untuk kartu tipe (sama dengan editor web).
        let inner = r.w - 32.0;
        let mut chars = b.kind_label.chars();
        let kind_label: String = chars.next().into_iter().flat_map(char::to_uppercase).chain(chars).collect();

        match b.kind {
            BoxKind::Member => {
                // Baris tidak menutupi garis tepi kartunya.
                let bounds = self.rect(r.x + 1.0, r.y, r.w - 2.0, r.h);
                self.window
                    .paint_quad(quad(bounds, px(0.0), t.place_bg, px(0.0), t.place_bg, BorderStyle::Solid));
                // Garis yang lebih gelap memisahkan field dan method, seperti kompartemen class diagram.
                let color = if r.divider { t.edge } else { t.rule };
                let top = Bounds::new(bounds.origin, size(bounds.size.width, self.line(1.0)));
                self.window
                    .paint_quad(quad(top, px(0.0), color, px(0.0), color, BorderStyle::Solid));
                let row = Text {
                    family: FONT_MONO,
                    size: 11.5,
                    weight: FontWeight::NORMAL,
                    color: t.text,
                    italic: b.is_abstract,
                    underline: b.is_static,
                };
                let y = r.y + (r.h - row.size * 1.2) / 2.0;
                if let Some(vis) = b.visibility {
                    let mark = Text {
                        color: t.muted,
                        italic: false,
                        underline: false,
                        ..row
                    };
                    self.text(vis, mark, r.x + 12.0, y, 10.0);
                }
                self.text(&b.text, row, r.x + 25.0, y, r.w - 37.0);
            }
            BoxKind::Region => {
                // Wilayah: bidang lembut bersudut 28 (sudut tempat 12 + padding wilayah 16).
                self.window.paint_quad(quad(
                    bounds,
                    self.radius(28.0),
                    t.region_bg,
                    px(1.0),
                    t.region_border,
                    BorderStyle::Solid,
                ));
                let head = Text {
                    underline: hovered,
                    ..name
                };
                let h = self.text(&b.text, head, r.x + 16.0, r.y + 8.0, inner);
                self.text(&kind_label, kind, r.x + 16.0, r.y + 9.0 + h, inner);
            }
            BoxKind::Card => {
                self.window.paint_quad(quad(
                    bounds,
                    self.radius(8.0),
                    t.place_bg,
                    px(1.0),
                    t.place_border,
                    BorderStyle::Solid,
                ));
                let inner = r.w - 24.0;
                let head = Text {
                    italic: b.is_abstract,
                    underline: hovered,
                    ..name
                };
                let mut y = r.y + 8.0;
                y += self.text(&b.text, head, r.x + 12.0, y, inner) + 1.0;
                y += self.text(&kind_label, kind, r.x + 12.0, y, inner) + 1.0;
                if let Some(ctor) = &b.detail {
                    self.text(ctor, detail, r.x + 12.0, y, inner);
                }
            }
            BoxKind::Place { opens } => {
                // Tempat: kartu bersudut 12 dengan garis rambut. Yang bisa dibuka bertanda `+`.
                let fill = if opens && hovered { t.fill } else { t.place_bg };
                self.window.paint_quad(quad(
                    bounds,
                    self.radius(12.0),
                    fill,
                    px(1.0),
                    t.place_border,
                    BorderStyle::Solid,
                ));
                let lines = [
                    (Some(b.text.as_str()), name),
                    (Some(kind_label.as_str()), kind),
                    (b.detail.as_deref(), detail),
                ];
                let gap = 2.0;
                let total: f32 = lines
                    .iter()
                    .filter(|l| l.0.is_some())
                    .map(|l| l.1.size * 1.2 + gap)
                    .sum::<f32>()
                    - gap;
                let mut y = r.y + (r.h - total) / 2.0;
                let room = if opens { inner - 12.0 } else { inner };
                for (i, (text, style)) in lines.into_iter().enumerate() {
                    let Some(text) = text else { continue };
                    y += self.text(text, style, r.x + 16.0, y, if i == 0 { room } else { inner }) + gap;
                }
                if opens {
                    let plus = Text {
                        weight: FontWeight::NORMAL,
                        color: t.muted,
                        ..name
                    };
                    self.text("+", plus, r.x + r.w - 22.0, r.y + 6.0, 12.0);
                }
            }
        }
    }

    fn edge(&mut self, e: &SceneEdge, hot: bool) {
        let Some(g) = e.geometry else { return };
        let color = if hot { self.theme.route } else { self.theme.edge };
        let width = if hot { 2.5 } else { 1.5 };
        let mut path = PathBuilder::stroke(px(width));
        if e.structural {
            // Relasi struktural (extends, implements, owns, refers): putus-putus, bukan kejadian runtime.
            path = path.dash_array(&[px(5.0), px(4.0)]);
        }
        path.move_to(self.at(g.curve.start()));
        match g.curve {
            Curve::Line(_, q) => path.line_to(self.at(q)),
            Curve::Quad(_, c, q) => path.curve_to(self.at(q), self.at(c)),
            Curve::Cubic(_, c1, c2, q) => path.cubic_bezier_to(self.at(q), self.at(c1), self.at(c2)),
        }
        if let Ok(path) = path.build() {
            self.window.paint_path(path, color);
        }

        // Kepala panah: segitiga dengan ujung di akhir garis.
        let tip = g.curve.end();
        let (dx, dy) = g.curve.end_direction();
        let len = if hot { 11.0 } else { 8.0 };
        let half = len / 2.0;
        let back = Pt {
            x: tip.x - dx * len,
            y: tip.y - dy * len,
        };
        let mut head = PathBuilder::fill();
        head.move_to(self.at(tip));
        head.line_to(self.pt(back.x - dy * half, back.y + dx * half));
        head.line_to(self.pt(back.x + dy * half, back.y - dx * half));
        head.close();
        if let Ok(head) = head.build() {
            self.window.paint_path(head, color);
        }
    }

    fn badge(&mut self, badge: &Badge) {
        let t = *self.theme;
        let bounds = self.rect(badge.at.x - badge.width / 2.0, badge.at.y - 10.0, badge.width, 20.0);
        self.window
            .paint_quad(quad(bounds, self.radius(6.0), t.route, px(0.0), t.route, BorderStyle::Solid));
        let number = Text {
            family: FONT_MONO,
            size: 12.0,
            weight: FontWeight::SEMIBOLD,
            color: t.on_route,
            italic: false,
            underline: false,
        };
        // Menlo: lebar tiap karakter 0,6 × ukuran huruf.
        let width = badge.text.chars().count() as f32 * 12.0 * 0.602;
        self.text(
            &badge.text,
            number,
            badge.at.x - width / 2.0,
            badge.at.y - 7.2,
            badge.width,
        );
    }
}
