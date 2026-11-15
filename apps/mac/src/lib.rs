//! App macOS untuk dim: buka satu file utama, edit teksnya, dan lihat petanya berubah selagi mengetik.

pub mod camera;
mod edit;
mod paint;
pub mod project;
mod syntax;
mod theme;
pub mod view;

use std::path::PathBuf;

use gpui::{App, Bounds, KeyBinding, Menu, MenuItem, WindowBounds, WindowOptions, prelude::*, px, size};

use gpui_elements::editable_text::actions::{
    Copy, Cut, DEFAULT_INPUT_CONTEXT, Paste, Redo, SelectAll, Undo, default_bindings,
};

use crate::view::{
    Cancel, Fit, Indent, Level1, Level2, Level3, Level4, MapView, NewFile, OpenFile, PanDown, PanLeft, PanRight, PanUp,
    Quit, Save, Submit, ToggleCode, ZoomIn, ZoomOut,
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
                items: vec![
                    MenuItem::action("File baru…", NewFile),
                    MenuItem::action("Buka file…", OpenFile),
                    MenuItem::separator(),
                    MenuItem::action("Simpan", Save),
                ],
                disabled: false,
            },
            Menu {
                name: "Edit".into(),
                items: vec![
                    MenuItem::action("Urungkan", Undo),
                    MenuItem::action("Ulangi", Redo),
                    MenuItem::separator(),
                    MenuItem::action("Potong", Cut),
                    MenuItem::action("Salin", Copy),
                    MenuItem::action("Tempel", Paste),
                    MenuItem::action("Pilih semua", SelectAll),
                ],
                disabled: false,
            },
            Menu {
                name: "Tampilan".into(),
                items: vec![
                    MenuItem::action("Tampilkan atau sembunyikan kode", ToggleCode),
                    MenuItem::separator(),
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
        KeyBinding::new("cmd-n", NewFile, None),
        KeyBinding::new("cmd-s", Save, None),
        KeyBinding::new("cmd-e", ToggleCode, None),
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
        // Di peta, ⌘Z mengurungkan edit lewat peta dan aksi file. Di editor kode, bawaan `text_area` yang dipakai.
        KeyBinding::new("cmd-z", Undo, Some("Map")),
        KeyBinding::new("cmd-shift-z", Redo, Some("Map")),
    ]);
    // Pintasan mengetik bawaan (panah, pilih, salin-tempel, urungkan) untuk editor kode.
    cx.bind_keys(default_bindings().as_keybindings(Some(DEFAULT_INPUT_CONTEXT)));
    // Yang diganti dari bawaan: Tab jadi dua spasi, Esc keluar dari kolom teks tanpa memindahkan kursor,
    // dan Enter di popover peta berarti "tambah".
    cx.bind_keys([
        KeyBinding::new("tab", Indent, Some(DEFAULT_INPUT_CONTEXT)),
        KeyBinding::new("escape", Cancel, Some(DEFAULT_INPUT_CONTEXT)),
        KeyBinding::new("escape", Cancel, Some("Map")),
        KeyBinding::new("enter", Submit, Some("Popover")),
        KeyBinding::new("enter", Submit, Some("Popover > EditableText")),
    ]);
}
