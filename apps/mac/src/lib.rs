//! App macOS untuk dim: buka satu file utama, lihat petanya, dan peta ikut berubah saat file disimpan.

pub mod camera;
mod paint;
pub mod project;
mod theme;
pub mod view;

use std::path::PathBuf;

use gpui::{App, Bounds, KeyBinding, Menu, MenuItem, WindowBounds, WindowOptions, prelude::*, px, size};

use crate::view::{
    Fit, Level1, Level2, Level3, Level4, MapView, OpenFile, PanDown, PanLeft, PanRight, PanUp, Quit, ZoomIn, ZoomOut,
};

/// Jalankan app. `entry`: file utama yang langsung dibuka.
pub fn run(entry: Option<PathBuf>) {
    gpui_platform::application().run(move |cx: &mut App| {
        cx.activate(true);
        cx.on_action(|_: &Quit, cx| cx.quit());
        bind_keys(cx);
        cx.set_menus(vec![
            Menu {
                name: "dim".into(),
                items: vec![MenuItem::action("Keluar dari dim", Quit)],
                disabled: false,
            },
            Menu {
                name: "File".into(),
                items: vec![MenuItem::action("Buka file…", OpenFile)],
                disabled: false,
            },
            Menu {
                name: "Tampilan".into(),
                items: vec![
                    MenuItem::action("Z1 Sistem", Level1),
                    MenuItem::action("Z2 Container", Level2),
                    MenuItem::action("Z3 Komponen", Level3),
                    MenuItem::action("Z4 Kode", Level4),
                    MenuItem::separator(),
                    MenuItem::action("Perbesar", ZoomIn),
                    MenuItem::action("Perkecil", ZoomOut),
                    MenuItem::action("Pas ke layar", Fit),
                ],
                disabled: false,
            },
        ]);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        let bounds = Bounds::centered(None, size(px(1280.0), px(800.0)), cx);
        cx.open_window(
            WindowOptions::new()
                .window_bounds(Some(WindowBounds::Windowed(bounds)))
                .window_min_size(Some(size(px(720.0), px(480.0)))),
            |window, cx| cx.new(|cx| MapView::new(entry, window, cx)),
        )
        .expect("jendela utama terbuka");
    });
}

/// Pintasan keyboard app. Terpisah supaya test jendela memakai daftar yang sama.
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("cmd-o", OpenFile, None),
        KeyBinding::new("cmd-=", ZoomIn, None),
        KeyBinding::new("cmd-+", ZoomIn, None),
        KeyBinding::new("cmd--", ZoomOut, None),
        KeyBinding::new("cmd-0", Fit, None),
        KeyBinding::new("cmd-1", Level1, None),
        KeyBinding::new("cmd-2", Level2, None),
        KeyBinding::new("cmd-3", Level3, None),
        KeyBinding::new("cmd-4", Level4, None),
        KeyBinding::new("left", PanLeft, Some("Map")),
        KeyBinding::new("right", PanRight, Some("Map")),
        KeyBinding::new("up", PanUp, Some("Map")),
        KeyBinding::new("down", PanDown, Some("Map")),
    ]);
}
