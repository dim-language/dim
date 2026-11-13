//! Jendela utama: kanvas peta yang memenuhi jendela, dengan panel mengambang di atasnya.

use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use dim::model::Model;
use dim_map::layout::{CARD_HEAD, HEADER};
use dim_map::scene::{BoxKind, Scene, scene};
use dim_map::{LEVELS, Tree};
use gpui::{
    Context, Div, ElementId, FocusHandle, FontWeight, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent,
    PathPromptOptions, PinchEvent, Pixels, Point, ScrollDelta, ScrollWheelEvent, SharedString, Stateful, Task, Window,
    WindowAppearance, actions, canvas, div, prelude::*, px,
};
use notify::RecommendedWatcher;

use crate::camera::{Camera, Insets};
use crate::paint::{Highlight, paint_scene};
use crate::project::{self, Problem};
use crate::theme::{FONT_MONO, FONT_UI, Theme};

actions!(
    dim,
    [
        Quit, OpenFile, ZoomIn, ZoomOut, Fit, Level1, Level2, Level3, Level4, PanLeft, PanRight, PanUp, PanDown
    ]
);

/// Level saat file pertama kali dibuka: sistem beserta container-nya.
const FIRST_LEVEL: u8 = 2;
const SIDE_WIDTH: f32 = 280.0;
/// Jarak panel ke tepi jendela; sama dengan `--gutter` di editor web.
const MARGIN: f32 = 12.0;
/// Pointer boleh bergeser sejauh ini dan tetap dihitung klik, bukan geser peta.
const CLICK_SLOP: f32 = 4.0;
const PAN_STEP: f32 = 80.0;

struct Drag {
    last: Point<Pixels>,
    travelled: f32,
}

pub struct MapView {
    focus: FocusHandle,
    /// File utama yang sedang dibuka.
    entry: Option<PathBuf>,
    /// File utama tidak terbaca.
    read_error: Option<String>,
    /// Model valid terakhir. Tetap ditampilkan selama teks sedang error.
    model: Option<Model>,
    problems: Vec<Problem>,
    /// Peta berasal dari versi sebelum error yang sekarang.
    stale: bool,

    expanded: HashSet<String>,
    flow: Option<String>,
    pinned: Option<usize>,
    hover_route: Option<usize>,
    hover_box: Option<String>,
    scene: Option<Rc<Scene>>,
    level: Option<u8>,

    camera: Camera,
    fit_pending: bool,
    drag: Option<Drag>,
    titled: Option<PathBuf>,
    appearance: Option<WindowAppearance>,

    watched: BTreeSet<PathBuf>,
    watcher: Option<RecommendedWatcher>,
    changes: async_channel::Sender<()>,
    _reload: Task<()>,
}

impl MapView {
    pub fn new(entry: Option<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);

        // Editor sering menulis file dalam beberapa langkah; tunggu sebentar lalu baca sekali.
        let (changes, incoming) = async_channel::unbounded::<()>();
        let reload = cx.spawn(async move |this, cx| {
            while incoming.recv().await.is_ok() {
                cx.background_executor().timer(Duration::from_millis(60)).await;
                while incoming.try_recv().is_ok() {}
                if this.update(cx, |view, cx| view.reload(cx)).is_err() {
                    break;
                }
            }
        });

        let mut view = MapView {
            focus,
            entry: None,
            read_error: None,
            model: None,
            problems: Vec::new(),
            stale: false,
            expanded: HashSet::new(),
            flow: None,
            pinned: None,
            hover_route: None,
            hover_box: None,
            scene: None,
            level: None,
            camera: Camera::default(),
            fit_pending: false,
            drag: None,
            titled: None,
            appearance: None,
            watched: BTreeSet::new(),
            watcher: None,
            changes,
            _reload: reload,
        };
        if let Some(entry) = entry {
            view.open(entry, cx);
        }
        view
    }

    pub fn open(&mut self, entry: PathBuf, cx: &mut Context<Self>) {
        self.entry = Some(entry.canonicalize().unwrap_or(entry));
        self.model = None;
        self.scene = None;
        self.flow = None;
        self.reload(cx);
    }

    /// Baca ulang dari disk. Kalau hasilnya error, peta valid terakhir dipertahankan.
    pub fn reload(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.entry.clone() else { return };
        match project::compile(&entry) {
            Err(message) => {
                self.read_error = Some(message);
                self.problems.clear();
                self.stale = self.model.is_some();
                self.watch(entry.parent().map(PathBuf::from).into_iter().collect());
            }
            Ok(compiled) => {
                self.read_error = None;
                self.problems = compiled.problems;
                self.watch(compiled.folders);
                match compiled.model {
                    None => self.stale = self.model.is_some(),
                    Some(model) => {
                        let first = self.model.is_none();
                        let tree = Tree::new(&model);
                        if first {
                            self.expanded = tree.expanded_for_level(FIRST_LEVEL);
                            self.fit_pending = true;
                        } else {
                            // Yang masih ada tetap terbuka, supaya pandangan tidak berubah saat mengetik.
                            self.expanded.retain(|id| tree.has_children(id));
                            self.flow.take_if(|id| tree.flow(id).is_none());
                        }
                        self.pinned = None;
                        self.hover_route = None;
                        self.model = Some(model);
                        self.stale = false;
                        self.rebuild();
                    }
                }
            }
        }
        cx.notify();
    }

    fn watch(&mut self, folders: BTreeSet<PathBuf>) {
        if folders == self.watched && self.watcher.is_some() {
            return;
        }
        let changes = self.changes.clone();
        self.watcher = project::watch(&folders, move || {
            changes.try_send(()).ok();
        })
        .ok();
        self.watched = folders;
    }

    /// Paksa tema terang atau gelap. `None`: ikut pengaturan sistem.
    pub fn set_appearance(&mut self, appearance: Option<WindowAppearance>, cx: &mut Context<Self>) {
        self.appearance = appearance;
        cx.notify();
    }

    pub fn camera(&self) -> Camera {
        self.camera
    }

    /// Peta yang sedang digambar, kalau ada.
    pub fn scene(&self) -> Option<&Scene> {
        self.scene.as_deref()
    }

    /// Level Z1–Z4 yang cocok dengan elemen yang sedang terbuka.
    pub fn level(&self) -> Option<u8> {
        self.level
    }

    /// Peta berasal dari versi sebelum error yang sekarang.
    pub fn is_stale(&self) -> bool {
        self.stale
    }

    fn rebuild(&mut self) {
        let Some(model) = &self.model else {
            self.scene = None;
            return;
        };
        let tree = Tree::new(model);
        self.level = tree.level_of(&self.expanded);
        self.scene = Some(Rc::new(scene(&tree, &self.expanded, self.flow.as_deref())));
        self.hover_box = None;
    }

    pub fn set_level(&mut self, level: u8, cx: &mut Context<Self>) {
        let Some(model) = &self.model else { return };
        self.expanded = Tree::new(model).expanded_for_level(level);
        self.pinned = None;
        self.fit_pending = true;
        self.rebuild();
        cx.notify();
    }

    fn toggle(&mut self, id: &str, cx: &mut Context<Self>) {
        if self.expanded.contains(id) {
            // Menutup wilayah juga menutup semua isinya.
            let inside = format!("{id}.");
            self.expanded.retain(|x| x != id && !x.starts_with(&inside));
        } else {
            self.expanded.insert(id.to_string());
        }
        self.pinned = None;
        self.rebuild();
        cx.notify();
    }

    /// Sorot satu alur, atau lepas sorotannya kalau sudah dipilih.
    pub fn toggle_flow(&mut self, id: &str, cx: &mut Context<Self>) {
        self.flow = if self.flow.as_deref() == Some(id) {
            None
        } else {
            Some(id.to_string())
        };
        self.pinned = None;
        self.rebuild();
        cx.notify();
    }

    fn toggle_pin(&mut self, route: usize, cx: &mut Context<Self>) {
        self.pinned = if self.pinned == Some(route) { None } else { Some(route) };
        if self.pinned.is_some() && self.flow.is_some() {
            // Menyematkan satu panah melepas sorotan flow.
            self.flow = None;
            self.rebuild();
        }
        cx.notify();
    }

    /// Kotak di bawah pointer yang bereaksi terhadap klik: tempat yang bisa dibuka, atau kepala wilayah/kartu.
    fn toggle_target(&self, at: Point<Pixels>) -> Option<&str> {
        let scene = self.scene.as_ref()?;
        let (x, y) = self.camera.to_map((f32::from(at.x), f32::from(at.y)));
        let hit = scene.boxes.iter().rev().find(|b| {
            let r = &b.rect;
            x >= r.x && x <= r.x + r.w && y >= r.y && y <= r.y + r.h
        })?;
        let head = match hit.kind {
            BoxKind::Place { opens: true } => hit.rect.h,
            BoxKind::Region => HEADER,
            BoxKind::Card => CARD_HEAD,
            BoxKind::Place { opens: false } | BoxKind::Member => return None,
        };
        (y <= hit.rect.y + head).then_some(hit.rect.id.as_str())
    }

    fn insets(&self) -> Insets {
        Insets {
            top: 76.0,
            right: if self.scene.is_some() {
                SIDE_WIDTH + MARGIN * 2.0
            } else {
                MARGIN
            },
            bottom: MARGIN + 8.0,
            left: MARGIN + 8.0,
        }
    }

    fn zoom_by(&mut self, factor: f32, window: &Window, cx: &mut Context<Self>) {
        let view = window.viewport_size();
        self.camera
            .zoom_at(factor, (f32::from(view.width) / 2.0, f32::from(view.height) / 2.0));
        cx.notify();
    }

    fn pan_by(&mut self, dx: f32, dy: f32, cx: &mut Context<Self>) {
        self.camera.pan(dx, dy);
        cx.notify();
    }

    fn open_file(&mut self, _: &OpenFile, _: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Buka".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                this.update(cx, |view, cx| view.open(path, cx)).ok();
            }
        })
        .detach();
    }

    fn mouse_down(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        self.drag = Some(Drag {
            last: event.position,
            travelled: 0.0,
        });
    }

    fn mouse_move(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
        }
        if let Some(drag) = &mut self.drag {
            let dx = f32::from(event.position.x - drag.last.x);
            let dy = f32::from(event.position.y - drag.last.y);
            drag.travelled += dx.abs() + dy.abs();
            drag.last = event.position;
            if drag.travelled > CLICK_SLOP {
                self.camera.pan(dx, dy);
                cx.notify();
            }
            return;
        }
        let hover = self.toggle_target(event.position).map(str::to_string);
        if hover != self.hover_box {
            self.hover_box = hover;
            cx.notify();
        }
    }

    fn mouse_up(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else { return };
        if drag.travelled <= CLICK_SLOP
            && let Some(id) = self.toggle_target(event.position).map(str::to_string)
        {
            self.toggle(&id, cx);
        }
    }

    fn scroll(&mut self, event: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        let (dx, dy) = match event.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x), f32::from(p.y)),
            ScrollDelta::Lines(l) => (l.x * 20.0, l.y * 20.0),
        };
        if event.modifiers.platform {
            let anchor = (f32::from(event.position.x), f32::from(event.position.y));
            self.camera.zoom_at((dy * 0.004).exp(), anchor);
        } else {
            self.camera.pan(dx, dy);
        }
        cx.notify();
    }

    fn pinch(&mut self, event: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        let anchor = (f32::from(event.position.x), f32::from(event.position.y));
        self.camera.zoom_at(1.0 + event.delta, anchor);
        cx.notify();
    }
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, pressed: bool, t: &Theme) -> Stateful<Div> {
    // Tombol kapsul tanpa garis: polos sampai di-hover, dan yang sedang aktif berlatar abu dengan teks tebal.
    let (bg, hover) = if pressed { (t.hover, t.hover) } else { (t.surface, t.fill) };
    let ink = t.ink;
    div()
        .id(id)
        .tab_index(0)
        .h(px(28.0))
        .px(px(12.0))
        .flex()
        .flex_none()
        .items_center()
        .rounded(px(14.0))
        .border_1()
        .border_color(bg)
        .bg(bg)
        .text_color(t.ink)
        .when(pressed, |s| s.font_weight(FontWeight::SEMIBOLD))
        .cursor_pointer()
        .hover_style(move |s| s.bg(hover))
        .focus_visible_style(move |s| s.border_color(ink).bg(hover))
        .child(label.into())
}

/// Panel mengambang: permukaan solid bersudut 20 dengan garis rambut dan bayangan lembut.
fn panel(t: &Theme) -> Div {
    div()
        .absolute()
        .occlude()
        .bg(t.surface)
        .border_color(t.rule)
        .border_1()
        .rounded(px(20.0))
        .shadow_lg()
}

fn heading(text: &'static str, t: &Theme) -> Div {
    div()
        .text_size(px(11.0))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.muted)
        .child(text)
}

impl MapView {
    fn toolbar(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let name = self
            .entry
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string());
        let mut bar = panel(t)
            .top(px(MARGIN))
            .left(px(MARGIN))
            .p(px(8.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .child(
                div()
                    .px(px(4.0))
                    .font_family(FONT_MONO)
                    .text_size(px(12.0))
                    .text_color(t.ink)
                    .child(name.unwrap_or_else(|| "Belum ada file".into())),
            )
            .child(
                button("open", "Buka file…", false, t).on_click(cx.listener(|view, _, window, cx| {
                    view.open_file(&OpenFile, window, cx);
                })),
            );
        if self.scene.is_none() {
            return bar;
        }

        // Z1–Z4 mengubah isi peta; kelompok di kanannya hanya mengubah ukuran tampilan.
        let mut levels = div().flex().items_center().gap(px(4.0)).child(heading("Level", t));
        for l in &LEVELS {
            let level = l.level;
            levels = levels.child(
                button(
                    ("level", level as usize),
                    format!("Z{level} {}", l.label),
                    self.level == Some(level),
                    t,
                )
                .on_click(cx.listener(move |view, _, _, cx| view.set_level(level, cx))),
            );
        }
        let zoom = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .child(heading("Ukuran", t))
            .child(
                button("zoom-out", "−", false, t).on_click(cx.listener(|view, _, window, cx| {
                    view.zoom_by(1.0 / 1.25, window, cx);
                })),
            )
            .child(
                div()
                    .w(px(44.0))
                    .text_size(px(12.0))
                    .font_family(FONT_MONO)
                    .text_color(t.text)
                    .flex()
                    .justify_center()
                    .child(format!("{:.0}%", self.camera.zoom * 100.0)),
            )
            .child(
                button("zoom-in", "+", false, t).on_click(cx.listener(|view, _, window, cx| {
                    view.zoom_by(1.25, window, cx);
                })),
            )
            .child(
                button("fit", "Pas ke layar", false, t).on_click(cx.listener(|view, _, _, cx| {
                    view.fit_pending = true;
                    cx.notify();
                })),
            );
        let rule = || div().w(px(1.0)).h(px(16.0)).bg(t.rule);
        bar = bar.child(rule()).child(levels).child(rule()).child(zoom);
        bar
    }

    fn side(&self, scene: &Scene, t: &Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut side = panel(t)
            .id("side")
            .top(px(MARGIN))
            .right(px(MARGIN))
            .bottom(px(MARGIN))
            .w(px(SIDE_WIDTH))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .overflow_y_scroll();

        let ends = |route: usize| format!("{} → {}", scene.edges[route].from, scene.edges[route].to);
        let meta = |text: String| div().text_size(px(11.5)).text_color(t.muted).child(text);

        if !scene.flows.is_empty() {
            side = side.child(heading("Alur", t));
            for (i, f) in scene.flows.iter().enumerate() {
                let id = f.id.clone();
                side = side.child(
                    button(("flow", i), f.name.clone(), f.selected, t)
                        .justify_between()
                        .gap(px(8.0))
                        .child(div().text_size(px(11.5)).child(format!("{} step", f.steps)))
                        .on_click(cx.listener(move |view, _, _, cx| view.toggle_flow(&id, cx))),
                );
            }
            if let Some(detail) = &scene.flow {
                if let Some(description) = &detail.description {
                    side = side.child(meta(description.clone()));
                }
                for (i, step) in detail.steps.iter().enumerate() {
                    side = side.child(
                        div()
                            .flex()
                            .gap(px(8.0))
                            .child(
                                div()
                                    .flex_none()
                                    .w(px(22.0))
                                    .h(px(20.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(px(6.0))
                                    .bg(t.route)
                                    .text_color(t.on_route)
                                    .font_family(FONT_MONO)
                                    .text_size(px(12.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child((i + 1).to_string()),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .text_color(t.ink)
                                    .child(ends(step.route))
                                    .child(meta(step.meta.clone())),
                            ),
                    );
                }
                if detail.hidden > 0 {
                    side = side.child(meta(format!(
                        "{} step tidak tampil karena relasinya berada di dalam satu elemen di level ini.",
                        detail.hidden
                    )));
                }
            }
            side = side.child(div().h(px(1.0)).flex_none().bg(t.rule));
        }

        side = side.child(heading("Panah", t));
        if scene.edges.is_empty() {
            return side.child(meta(
                "Tidak ada relasi antar elemen yang terlihat di level ini. Semua relasi berada di dalam satu elemen; buka elemen itu untuk melihatnya.".into(),
            ));
        }
        for (i, e) in scene.edges.iter().enumerate() {
            let pinned = self.pinned == Some(i);
            let hover = t.fill;
            let ink = t.ink;
            side = side.child(
                div()
                    .id(("route", i))
                    .tab_index(0)
                    .flex()
                    .flex_col()
                    .flex_none()
                    .px(px(8.0))
                    .py(px(6.0))
                    .rounded(px(8.0))
                    .border_1()
                    // Panah yang disematkan: garis vermilion, sama dengan warnanya di peta.
                    .border_color(if pinned { t.route } else { t.surface })
                    .text_color(t.ink)
                    .cursor_pointer()
                    .hover_style(move |s| s.bg(hover))
                    .focus_visible_style(move |s| s.border_color(ink).bg(hover))
                    .child(ends(i))
                    .child(meta(if pinned {
                        format!("disematkan · {}", e.meta)
                    } else {
                        e.meta.clone()
                    }))
                    .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                        let next = hovered.then_some(i);
                        if *hovered || view.hover_route == Some(i) {
                            view.hover_route = next;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |view, _, _, cx| view.toggle_pin(i, cx))),
            );
        }
        side
    }

    /// Kotak status di kiri bawah: file tidak terbaca, peta usang, error, dan warning.
    fn status(&self, t: &Theme) -> Option<Stateful<Div>> {
        let errors = self.problems.iter().filter(|p| p.error).count();
        let note = if let Some(message) = &self.read_error {
            let name = self.entry.as_ref().map(|p| p.display().to_string()).unwrap_or_default();
            Some(format!("Tidak bisa membaca {name}: {message}"))
        } else if self.stale {
            Some(format!(
                "Peta menampilkan versi valid terakhir. Perbaiki {errors} error untuk memperbarui."
            ))
        } else if errors > 0 {
            Some(format!("Peta muncul setelah {errors} error diperbaiki."))
        } else {
            None
        };
        if note.is_none() && self.problems.is_empty() {
            return None;
        }
        let mut status = panel(t)
            .id("status")
            .left(px(MARGIN))
            .bottom(px(MARGIN))
            .w(px(460.0))
            .max_h(px(260.0))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .overflow_y_scroll();
        if let Some(note) = note {
            status = status.child(div().text_color(t.ink).font_weight(FontWeight::SEMIBOLD).child(note));
        }
        for p in &self.problems {
            // Error dan warning dibedakan dengan label teks, bukan warna saja.
            let (label, color) = if p.error {
                ("Error", t.error)
            } else {
                ("Peringatan", t.muted)
            };
            status = status.child(
                div()
                    .flex()
                    .flex_col()
                    .flex_none()
                    .child(
                        div()
                            .font_family(FONT_MONO)
                            .text_size(px(11.5))
                            .text_color(color)
                            .child(format!("{label} {} · {}", p.code, p.at)),
                    )
                    .child(div().text_color(t.text).child(p.message.clone())),
            );
        }
        Some(status)
    }

    fn empty(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let (title, body) = if self.entry.is_none() {
            (
                "Buka file .dim untuk melihat petanya.",
                "Tulis file-nya di editor mana pun. Peta di sini ikut berubah setiap file disimpan.",
            )
        } else if self.read_error.is_some() {
            (
                "File tidak terbaca.",
                "Sebabnya ada di kotak kiri bawah. Peta muncul begitu file bisa dibaca.",
            )
        } else {
            (
                "Belum ada peta untuk ditampilkan.",
                "File ini masih punya error. Daftarnya ada di kotak kiri bawah; peta muncul begitu semuanya diperbaiki.",
            )
        };
        let mut message = div()
            .max_w(px(420.0))
            .flex()
            .flex_col()
            .items_start()
            .gap(px(10.0))
            .child(
                div()
                    .text_size(px(18.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.ink)
                    .child(title),
            )
            .child(div().text_color(t.text).child(body));
        if self.entry.is_none() {
            message = message.child(button("open-empty", "Buka file…", false, t).on_click(cx.listener(
                |view, _, window, cx| {
                    view.open_file(&OpenFile, window, cx);
                },
            )));
        }
        div()
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(message)
    }
}

impl Render for MapView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::for_appearance(self.appearance.unwrap_or_else(|| window.appearance()));
        if self.titled != self.entry {
            let name = self
                .entry
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|n| n.to_string_lossy().to_string());
            window.set_window_title(&name.map_or_else(|| "dim".to_string(), |n| format!("{n} · dim")));
            self.titled = self.entry.clone();
        }
        if self.fit_pending
            && let Some(scene) = &self.scene
        {
            let view = window.viewport_size();
            let view = (f32::from(view.width), f32::from(view.height));
            self.camera = Camera::fit((scene.width, scene.height), view, self.insets());
            self.fit_pending = false;
        }

        let mut root = div()
            .id("root")
            .key_context("Map")
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .bg(t.paper)
            .text_color(t.text)
            .font_family(FONT_UI)
            .text_size(px(13.0))
            .on_action(cx.listener(Self::open_file))
            .on_action(cx.listener(|view, _: &ZoomIn, window, cx| view.zoom_by(1.25, window, cx)))
            .on_action(cx.listener(|view, _: &ZoomOut, window, cx| view.zoom_by(1.0 / 1.25, window, cx)))
            .on_action(cx.listener(|view, _: &Fit, _, cx| {
                view.fit_pending = true;
                cx.notify();
            }))
            .on_action(cx.listener(|view, _: &Level1, _, cx| view.set_level(1, cx)))
            .on_action(cx.listener(|view, _: &Level2, _, cx| view.set_level(2, cx)))
            .on_action(cx.listener(|view, _: &Level3, _, cx| view.set_level(3, cx)))
            .on_action(cx.listener(|view, _: &Level4, _, cx| view.set_level(4, cx)))
            .on_action(cx.listener(|view, _: &PanLeft, _, cx| view.pan_by(PAN_STEP, 0.0, cx)))
            .on_action(cx.listener(|view, _: &PanRight, _, cx| view.pan_by(-PAN_STEP, 0.0, cx)))
            .on_action(cx.listener(|view, _: &PanUp, _, cx| view.pan_by(0.0, PAN_STEP, cx)))
            .on_action(cx.listener(|view, _: &PanDown, _, cx| view.pan_by(0.0, -PAN_STEP, cx)));

        if let Some(scene) = self.scene.clone() {
            let camera = self.camera;
            let route = self.hover_route.or(self.pinned);
            let hover = self.hover_box.clone();
            let painted = scene.clone();
            root = root
                .child(
                    div()
                        .id("map")
                        .absolute()
                        .size_full()
                        .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
                        .on_mouse_move(cx.listener(Self::mouse_move))
                        .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
                        .on_scroll_wheel(cx.listener(Self::scroll))
                        .on_pinch(cx.listener(Self::pinch))
                        .child(
                            canvas(
                                |_, _, _| {},
                                move |bounds, _, window, cx| {
                                    let highlight = Highlight {
                                        route,
                                        hover: hover.as_deref(),
                                    };
                                    paint_scene(&painted, camera, &t, &highlight, bounds, window, cx);
                                },
                            )
                            .size_full(),
                        ),
                )
                .child(self.side(&scene, &t, cx));
        } else {
            root = root.child(self.empty(&t, cx));
        }
        // Sebelum ada file, satu-satunya langkah adalah membukanya; tombolnya ada di tengah.
        if self.entry.is_some() {
            root = root.child(self.toolbar(&t, cx));
        }
        root.children(self.status(&t))
    }
}
