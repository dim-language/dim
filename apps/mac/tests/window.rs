//! Membuka jendela app di luar layar, memakainya seperti pengguna, dan memeriksa hasilnya.
//!
//! Set `DIM_WINDOW_SHOTS=<folder>` untuk menyimpan gambar tiap keadaan sebagai PNG.

use std::path::{Path, PathBuf};
use std::time::Duration;

use dim_mac::camera::Camera;
use dim_mac::view::{Level1, Level4, MapView, ZoomIn};
use dim_map::scene::BoxKind;
use gpui::{
    AnyWindowHandle, AppContext as _, Modifiers, MouseButton, ScrollDelta, ScrollWheelEvent, TouchPhase,
    VisualTestAppContext, WindowAppearance, WindowHandle, point, px,
};

const WIDTH: f32 = 1280.0;

struct Harness {
    cx: VisualTestAppContext,
    window: WindowHandle<MapView>,
    shots: Option<PathBuf>,
}

impl Harness {
    fn open(entry: Option<PathBuf>) -> Harness {
        let mut cx = VisualTestAppContext::new(gpui_platform::current_platform(false));
        cx.update(dim_mac::bind_keys);
        let window = cx
            .open_offscreen_window_default(|window, cx| cx.new(|cx| MapView::new(entry, window, cx)))
            .expect("jendela di luar layar terbuka");
        cx.run_until_parked();
        Harness {
            cx,
            window,
            shots: std::env::var_os("DIM_WINDOW_SHOTS").map(PathBuf::from),
        }
    }

    fn any(&self) -> AnyWindowHandle {
        self.window.into()
    }

    fn view<R>(&mut self, f: impl FnOnce(&mut MapView, &mut gpui::Context<MapView>) -> R) -> R {
        let window = self.window;
        let out = self
            .cx
            .update(|cx| window.update(cx, |view, _, cx| f(view, cx)))
            .expect("jendela masih ada");
        self.cx.run_until_parked();
        out
    }

    fn camera(&mut self) -> Camera {
        self.view(|v, _| v.camera())
    }

    /// Titik layar di tengah kotak pertama yang cocok.
    fn find(&mut self, pick: impl Fn(&dim_map::SceneBox) -> bool) -> gpui::Point<gpui::Pixels> {
        self.view(|v, _| {
            let c = v.camera();
            let b = v
                .scene()
                .expect("ada peta")
                .boxes
                .iter()
                .find(|b| pick(b))
                .expect("kotak ada");
            let (x, y) = (b.rect.x + b.rect.w / 2.0, b.rect.y + b.rect.h / 2.0);
            point(px(c.x + x * c.zoom), px(c.y + y * c.zoom))
        })
    }

    /// Gambar jendela sekarang. Mengembalikan jumlah piksel yang warnanya dekat `near`.
    fn shot(&mut self, name: &str, near: [u8; 3]) -> usize {
        let any = self.any();
        let (_, mono, subpixel, _) = self
            .cx
            .update_window(any, |_, window, _| window.rendered_primitive_counts())
            .expect("jendela masih ada");
        assert!(mono + subpixel > 0, "{name}: tidak ada teks yang tergambar");
        let image = self
            .cx
            .capture_screenshot(any)
            .expect("jendela bisa digambar ke gambar");
        if let Some(dir) = &self.shots {
            std::fs::create_dir_all(dir).expect("folder gambar bisa dibuat");
            image.save(dir.join(format!("{name}.png"))).expect("gambar tersimpan");
        }
        let close = |p: &image::Rgba<u8>| (0..3).all(|i| p.0[i].abs_diff(near[i]) <= 6);
        // Panel kode tidak dihitung: `->` di teks kode memang berwarna vermilion, seperti di editor web.
        let scale = image.width() as f32 / WIDTH;
        let in_code = |x: u32, y: u32| (x as f32) < 424.0 * scale && (y as f32) > 70.0 * scale;
        image
            .enumerate_pixels()
            .filter(|(x, y, p)| !in_code(*x, *y) && close(p))
            .count()
    }
}

fn example(file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/shop")
        .join(file)
}

/// Valid, dengan satu warning (W010) supaya kotak status ikut teruji.
const VALID: &str = r#"person pembeli "Pembeli";
system toko "Toko" {
  container web "Web";
}
pembeli -> toko.web "belanja";
"#;

/// Vermilion (terang dan gelap): hanya dipakai untuk yang sedang disorot.
fn route_pixels(h: &mut Harness, name: &str) -> usize {
    h.shot(name, [0xa8, 0x38, 0x0a]) + h.shot(name, [0xff, 0x8f, 0x6b])
}

fn main() {
    // Tanpa file: ajakan membuka file, tanpa peta.
    let mut empty = Harness::open(None);
    assert!(empty.view(|v, _| v.scene().is_none()));
    empty.shot("kosong", [0, 0, 0]);
    drop(empty);

    let mut h = Harness::open(Some(example("main.dim")));

    // Tampil pertama: level container, seluruh peta muat di area yang tidak tertutup panel.
    assert_eq!(h.view(|v, _| v.level()), Some(2));
    let (c, map_w) = h.view(|v, _| (v.camera(), v.scene().unwrap().width));
    assert!(
        c.x >= 0.0 && c.x + map_w * c.zoom <= WIDTH - 300.0,
        "peta tidak muat: {c:?}"
    );
    // Satu-satunya vermilion yang selalu ada: rute kecil di logo toolbar.
    let logo = route_pixels(&mut h, "z2");
    assert!(
        (1..=60).contains(&logo),
        "belum ada yang disorot, jadi vermilion hanya boleh ada di logo: {logo} piksel"
    );
    for (name, appearance) in [
        ("z2-gelap", WindowAppearance::Dark),
        ("z2-terang", WindowAppearance::Light),
    ] {
        h.view(|v, cx| v.set_appearance(Some(appearance), cx));
        h.shot(name, [0, 0, 0]);
    }

    // Menggulir editor kode: teks berwarna dan nomor baris ikut bergeser bersama kursor dan pilihan.
    let wheel = |x: f32, y: f32| ScrollWheelEvent {
        position: point(px(200.0), px(400.0)),
        delta: ScrollDelta::Pixels(point(px(x), px(y))),
        modifiers: Modifiers::default(),
        touch_phase: TouchPhase::Moved,
    };
    h.cx.simulate_event(h.any(), wheel(-90.0, -170.0));
    h.cx.simulate_click(h.any(), point(px(200.0), px(400.0)), Modifiers::default());
    h.cx.simulate_keystrokes(h.any(), "shift-down shift-down");
    h.shot("gulir", [0, 0, 0]);
    h.cx.simulate_event(h.any(), wheel(90.0, 170.0));

    // Cmd-4 lewat keymap: semua terbuka sampai kode.
    h.cx.simulate_keystrokes(h.any(), "cmd-4");
    assert_eq!(h.view(|v, _| v.level()), Some(4));
    h.shot("z4", [0, 0, 0]);

    // Menyorot alur: panah dan nomor langkahnya menyala.
    let flow = h.view(|v, _| v.scene().unwrap().flows[0].id.clone());
    h.view(|v, cx| v.toggle_flow(&flow, cx));
    assert!(h.view(|v, _| !v.scene().unwrap().badges.is_empty()));
    assert!(
        route_pixels(&mut h, "alur") > logo + 200,
        "alur yang dipilih harus terlihat menyala"
    );
    h.view(|v, cx| v.toggle_flow(&flow, cx));

    // Klik tempat yang bisa dibuka: jadi wilayah. Klik kepalanya: tertutup lagi.
    h.cx.dispatch_action(h.any(), Level1);
    assert_eq!(h.view(|v, _| v.level()), Some(1));
    let at = h.find(|b| b.kind == BoxKind::Place { opens: true });
    h.cx.simulate_click(h.any(), at, Modifiers::default());
    assert_eq!(
        h.view(|v, _| v.level()),
        None,
        "satu elemen terbuka: bukan lagi level baku"
    );
    let region = h.view(|v, _| {
        let c = v.camera();
        let b = v
            .scene()
            .unwrap()
            .boxes
            .iter()
            .find(|b| b.kind == BoxKind::Region)
            .expect("ada wilayah");
        point(
            px(c.x + (b.rect.x + 30.0) * c.zoom),
            px(c.y + (b.rect.y + 12.0) * c.zoom),
        )
    });
    h.shot("buka-satu", [0, 0, 0]);
    h.cx.simulate_click(h.any(), region, Modifiers::default());
    assert_eq!(h.view(|v, _| v.level()), Some(1));

    // Geser: menyeret kanvas memindahkan pandangan, tidak membuka apa pun.
    let before = h.camera();
    let start = h.find(|b| b.kind == BoxKind::Place { opens: true });
    let end = point(start.x + px(120.0), start.y + px(40.0));
    h.cx.simulate_mouse_down(h.any(), start, MouseButton::Left, Modifiers::default());
    h.cx.simulate_mouse_move(h.any(), end, MouseButton::Left, Modifiers::default());
    h.cx.simulate_mouse_up(h.any(), end, MouseButton::Left, Modifiers::default());
    let after = h.camera();
    assert!(
        (after.x - before.x - 120.0).abs() < 0.5 && (after.y - before.y - 40.0).abs() < 0.5,
        "{after:?}"
    );
    assert_eq!(h.view(|v, _| v.level()), Some(1), "menyeret tidak boleh dihitung klik");

    // Perbesar: Cmd+scroll di bawah pointer, dan Cmd-= dari keyboard.
    let scroll = ScrollWheelEvent {
        position: end,
        delta: ScrollDelta::Pixels(point(px(0.0), px(60.0))),
        modifiers: Modifiers::command(),
        touch_phase: TouchPhase::Moved,
    };
    h.cx.simulate_event(h.any(), scroll);
    let zoomed = h.camera();
    assert!(zoomed.zoom > after.zoom);
    h.cx.dispatch_action(h.any(), ZoomIn);
    assert!(h.camera().zoom > zoomed.zoom);
    h.cx.dispatch_action(h.any(), Level4);

    // File berubah di disk. Error: peta lama bertahan dan ditandai usang. Diperbaiki: peta baru.
    let dir = std::env::temp_dir().join(format!("dim-mac-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("main.dim");
    std::fs::write(&file, VALID).unwrap();
    let mut h = Harness::open(Some(file.clone()));
    let boxes = h.view(|v, _| v.scene().expect("model valid").boxes.len());
    h.shot("peringatan", [0, 0, 0]);

    std::fs::write(&file, format!("{VALID}system rusak {{\n")).unwrap();
    h.view(|v, cx| v.reload(cx));
    assert!(h.view(|v, _| v.is_stale() && v.scene().is_some_and(|s| s.boxes.len() == boxes)));
    h.shot("usang", [0, 0, 0]);

    // Kali ini tanpa `reload`: perubahan harus sampai lewat pemantau file.
    std::fs::write(&file, format!("{VALID}system gudang \"Gudang\";\n")).unwrap();
    let mut seen = false;
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(50));
        h.cx.advance_clock(Duration::from_millis(100));
        h.cx.run_until_parked();
        if h.view(|v, _| !v.is_stale() && v.scene().is_some_and(|s| s.boxes.len() == boxes + 1)) {
            seen = true;
            break;
        }
    }
    assert!(seen, "perubahan file di disk tidak sampai ke peta");

    // Editor kode: mengetik mengubah peta sebelum disimpan, dan menyimpan menulis ke disk.
    let on_disk = std::fs::read_to_string(&file).unwrap();
    assert_eq!(h.view(|v, cx| v.text("main.dim", cx)), Some(on_disk.clone()));
    let boxes = h.view(|v, _| v.scene().unwrap().boxes.len());
    let edited = format!("{on_disk}system kantor \"Kantor\";\n");
    h.view(|v, cx| v.set_text("main.dim", &edited, cx));
    assert!(h.view(|v, cx| v.is_dirty(cx)));
    assert_eq!(h.view(|v, _| v.scene().unwrap().boxes.len()), boxes + 1);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), on_disk, "belum disimpan");

    // Klik di editor lalu ketik: teks masuk di posisi kursor.
    h.cx.simulate_click(h.any(), point(px(200.0), px(140.0)), Modifiers::default());
    h.cx.simulate_input(h.any(), "// catatan ");
    assert!(h.view(|v, cx| v.text("main.dim", cx)).unwrap().contains("// catatan "));
    h.shot("kode", [0, 0, 0]);

    // Teks yang error: peta lama bertahan, lalu Cmd-S tetap menyimpan apa adanya.
    h.view(|v, cx| v.set_text("main.dim", &format!("{edited}system rusak {{\n"), cx));
    assert!(h.view(|v, _| v.is_stale()));
    h.shot("kode-error", [0, 0, 0]);
    h.view(|v, cx| v.set_text("main.dim", &edited, cx));
    h.cx.simulate_keystrokes(h.any(), "cmd-s");
    assert!(h.view(|v, cx| !v.is_dirty(cx)));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);

    // Edit lewat peta. Klik kanan kepala wilayah, ketik nama, Enter: elemen baru masuk ke teks dan ke peta.
    let head = |h: &mut Harness, id: &str| {
        h.view(|v, _| {
            let c = v.camera();
            let b = v
                .scene()
                .unwrap()
                .boxes
                .iter()
                .find(|b| b.rect.id == id)
                .expect("kotak ada");
            point(
                px(c.x + (b.rect.x + 24.0) * c.zoom),
                px(c.y + (b.rect.y + 12.0) * c.zoom),
            )
        })
    };
    let toko = head(&mut h, "toko");
    h.cx.simulate_mouse_down(h.any(), toko, MouseButton::Right, Modifiers::default());
    h.cx.simulate_mouse_up(h.any(), toko, MouseButton::Right, Modifiers::default());
    assert!(h.view(|v, _| v.popover_open()), "klik kanan membuka popover tambah");
    h.cx.simulate_input(h.any(), "Admin Panel");
    h.shot("popover", [0, 0, 0]);
    h.cx.simulate_keystrokes(h.any(), "enter");
    assert!(h.view(|v, _| !v.popover_open()));
    let text = h.view(|v, cx| v.text("main.dim", cx)).unwrap();
    assert!(text.contains("  container admin_panel \"Admin Panel\";\n}"), "{text}");
    assert!(h.view(|v, _| v.scene().unwrap().boxes.iter().any(|b| b.rect.id == "toko.admin_panel")));

    // Option-seret dari satu kotak ke kotak lain: panah baru, dengan label dari popover.
    let (from, to) = (head(&mut h, "pembeli"), head(&mut h, "toko.admin_panel"));
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    h.cx.simulate_mouse_down(h.any(), from, MouseButton::Left, alt);
    h.cx.simulate_mouse_move(h.any(), to, MouseButton::Left, alt);
    h.shot("tarik-panah", [0, 0, 0]);
    h.cx.simulate_mouse_up(h.any(), to, MouseButton::Left, alt);
    assert!(
        h.view(|v, _| v.popover_open()),
        "melepas di kotak lain menanyakan label"
    );
    h.cx.simulate_input(h.any(), "ambil barang");
    h.cx.simulate_keystrokes(h.any(), "enter");
    let text = h.view(|v, cx| v.text("main.dim", cx)).unwrap();
    assert!(
        text.ends_with("pembeli -> toko.admin_panel \"ambil barang\";\n"),
        "{text}"
    );
    h.shot("peta-edit", [0, 0, 0]);
    let main = |h: &mut Harness| h.view(|v, cx| v.text("main.dim", cx)).unwrap();
    let ids = |h: &mut Harness| -> Vec<String> {
        h.view(|v, _| v.scene().unwrap().boxes.iter().map(|b| b.rect.id.clone()).collect())
    };

    // Ganti nama: hanya nama tampilan; id dan panahnya tetap.
    h.view(|v, cx| v.rename_element("toko.admin_panel", "Panel Admin", cx))
        .unwrap();
    assert!(main(&mut h).contains("  container admin_panel \"Panel Admin\";\n"));
    assert!(main(&mut h).contains("pembeli -> toko.admin_panel \"ambil barang\";"));
    // ⌘Z di peta mengurungkannya, ⌘⇧Z mengulanginya.
    h.cx.simulate_keystrokes(h.any(), "cmd-z");
    assert!(main(&mut h).contains("container admin_panel \"Admin Panel\";"));
    assert!(h.view(|v, _| v.notice().is_some_and(|n| n.starts_with("Diurungkan"))));
    h.cx.simulate_keystrokes(h.any(), "cmd-shift-z");
    assert!(main(&mut h).contains("container admin_panel \"Panel Admin\";"));

    // Pindah: ke sistem lain. Panah yang merujuknya ikut ditulis ulang.
    let moved = h
        .view(|v, cx| v.move_element("toko.admin_panel", "gudang", cx))
        .unwrap();
    assert_eq!(moved, "gudang.admin_panel");
    let text = main(&mut h);
    assert!(
        text.contains("system gudang \"Gudang\" {\n  container admin_panel \"Panel Admin\";\n}"),
        "{text}"
    );
    assert!(
        text.contains("pembeli -> gudang.admin_panel \"ambil barang\";"),
        "{text}"
    );
    assert!(!text.contains("toko.admin_panel"), "{text}");
    assert!(ids(&mut h).contains(&"gudang.admin_panel".to_string()));
    assert!(
        h.view(|v, cx| v.move_element("gudang.admin_panel", "pembeli", cx))
            .is_err(),
        "container tidak boleh di dalam person"
    );
    h.shot("pindah", [0, 0, 0]);

    // Hapus: elemen beserta panah yang menyentuhnya. Diurungkan: semuanya kembali.
    assert_eq!(h.view(|v, _| v.delete_reach("gudang")), (1, 1));
    let before_delete = main(&mut h);
    h.view(|v, cx| v.delete_element("gudang", cx)).unwrap();
    let text = main(&mut h);
    assert!(!text.contains("gudang") && !text.contains("admin_panel"), "{text}");
    assert!(!ids(&mut h).iter().any(|id| id.starts_with("gudang")));
    h.view(|v, cx| v.undo(cx));
    assert_eq!(main(&mut h), before_delete);

    // Panah: label diganti lalu dihapus lewat daftar relasi panah yang disematkan.
    let relations = h.view(|v, _| v.route_relations(0));
    assert_eq!(relations.len(), 1);
    let edge = relations[0].id.clone();
    h.view(|v, cx| v.relabel_relation(&edge, "beli", cx)).unwrap();
    assert!(main(&mut h).contains("pembeli -> toko.web \"beli\";"));
    h.view(|v, cx| v.delete_relation(&edge, cx)).unwrap();
    assert!(!main(&mut h).contains("pembeli -> toko.web"));
    h.view(|v, cx| v.undo(cx));
    h.view(|v, cx| v.undo(cx));
    assert_eq!(main(&mut h), before_delete);

    // Selama teks error, peta (versi valid terakhir) tetap bisa dipakai mengedit bagian yang tidak sedang
    // diedit. Bagian yang sedang rusak ditolak.
    h.view(|v, cx| v.set_text("main.dim", &format!("{before_delete}system rusak {{\n"), cx));
    assert!(h.view(|v, _| v.is_stale()));
    h.view(|v, cx| v.rename_element("toko.web", "Toko Web", cx)).unwrap();
    h.view(|v, cx| v.add_element(None, "person", "Kurir", cx)).unwrap();
    let text = main(&mut h);
    assert!(text.contains("container web \"Toko Web\";"), "{text}");
    assert!(text.ends_with("person kurir \"Kurir\";\nsystem rusak {\n"), "{text}");
    let broken = text.replace("container web \"Toko Web\";", "container web \"Toko Web\" {");
    h.view(|v, cx| v.set_text("main.dim", &broken, cx));
    assert!(
        h.view(|v, cx| v.rename_element("toko.web", "Situs", cx))
            .is_err_and(|e| e.contains("sedang diedit")),
        "bagian yang sedang diedit tidak boleh diubah dari peta"
    );
    h.view(|v, cx| v.set_text("main.dim", &before_delete, cx));
    assert!(!h.view(|v, _| v.is_stale()));
    let text = before_delete;
    h.view(|v, cx| v.save(cx));
    assert_eq!(std::fs::read_to_string(&file).unwrap(), text);

    // File proyek: tambah (di-import dari file utama), ganti nama (import ikut), hapus (import dibuang).
    let name = h.view(|v, cx| v.create_file(&dir.join("gudang.dim"), cx)).unwrap();
    assert_eq!(name, "gudang.dim");
    assert!(
        h.view(|v, cx| v.text("main.dim", cx))
            .unwrap()
            .starts_with("import \"gudang.dim\";\n")
    );
    assert_eq!(h.view(|v, cx| v.text("gudang.dim", cx)), Some(String::new()));
    h.shot("file-baru", [0, 0, 0]);
    h.view(|v, cx| v.rename_file("gudang.dim", &dir.join("stok.dim"), cx))
        .unwrap();
    assert!(dir.join("stok.dim").exists() && !dir.join("gudang.dim").exists());
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .starts_with("import \"stok.dim\";\n")
    );
    assert_eq!(h.view(|v, cx| v.text("stok.dim", cx)), Some(String::new()));
    // Ganti nama file bisa diurungkan dan diulangi. Sebelum ganti nama, import-nya masih ketikan yang
    // belum disimpan; setelah diurungkan, ia kembali sebagai ketikan.
    h.view(|v, cx| v.undo(cx));
    assert!(dir.join("gudang.dim").exists() && !dir.join("stok.dim").exists());
    assert!(!std::fs::read_to_string(&file).unwrap().contains("import"));
    assert!(main(&mut h).starts_with("import \"gudang.dim\";\n"));
    assert!(h.view(|v, cx| v.is_dirty(cx)));
    h.view(|v, cx| v.redo(cx));
    assert!(dir.join("stok.dim").exists() && !dir.join("gudang.dim").exists());
    assert!(
        h.view(|v, cx| !v.is_dirty(cx)),
        "{:?}",
        h.view(|v, _| v.notice().map(str::to_string))
    );
    assert!(main(&mut h).starts_with("import \"stok.dim\";\n"));
    assert!(
        h.view(|v, cx| v.delete_file("main.dim", false, cx)).is_err(),
        "file utama tidak boleh dihapus"
    );
    // Ketikan yang belum disimpan ikut kembali saat hapus file diurungkan.
    std::fs::write(dir.join("stok.dim"), "person gudang \"Gudang\";\n").unwrap();
    h.view(|v, cx| v.reload(cx));
    let typed = format!("{}// belum disimpan\n", main(&mut h));
    h.view(|v, cx| v.set_text("main.dim", &typed, cx));
    h.view(|v, cx| v.delete_file("stok.dim", false, cx)).unwrap();
    assert!(!dir.join("stok.dim").exists());
    assert!(!std::fs::read_to_string(&file).unwrap().contains("import"));
    assert_eq!(h.view(|v, cx| v.text("stok.dim", cx)), None);
    h.shot("hapus-file", [0, 0, 0]);
    h.view(|v, cx| v.undo(cx));
    assert_eq!(
        std::fs::read_to_string(dir.join("stok.dim")).unwrap(),
        "person gudang \"Gudang\";\n"
    );
    assert_eq!(main(&mut h), typed);
    assert!(
        h.view(|v, cx| v.is_dirty(cx)),
        "ketikannya kembali sebagai belum disimpan"
    );
    h.view(|v, cx| v.save(cx));
    h.view(|v, cx| v.delete_file("stok.dim", false, cx)).unwrap();

    // File berubah di disk saat ada ketikan belum disimpan: tidak ada yang ditimpa sampai pengguna memilih.
    let mine = format!("{}// ketikanku\n", std::fs::read_to_string(&file).unwrap());
    let theirs = format!("{VALID}// dari editor lain\n");
    h.view(|v, cx| v.set_text("main.dim", &mine, cx));
    std::fs::write(&file, &theirs).unwrap();
    h.view(|v, cx| v.reload(cx));
    assert!(h.view(|v, _| v.has_conflict("main.dim")));
    assert_eq!(h.view(|v, cx| v.text("main.dim", cx)).unwrap(), mine);
    h.cx.simulate_keystrokes(h.any(), "cmd-s");
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        theirs,
        "simpan tidak boleh menimpa selama konflik"
    );
    h.shot("konflik", [0, 0, 0]);
    h.view(|v, cx| v.resolve_conflict("main.dim", true, cx));
    assert_eq!(h.view(|v, cx| v.text("main.dim", cx)).unwrap(), theirs);
    assert!(h.view(|v, cx| !v.is_dirty(cx) && !v.has_conflict("main.dim")));

    // Cmd-E menyembunyikan panel kode; peta mengambil ruangnya.
    let with_code = h.camera();
    h.cx.simulate_keystrokes(h.any(), "cmd-e");
    assert!(
        h.camera().x < with_code.x,
        "peta harus bergeser ke kiri saat panel kode ditutup"
    );
    std::fs::remove_dir_all(&dir).ok();

    println!("jendela: semua pemeriksaan lulus");
}
