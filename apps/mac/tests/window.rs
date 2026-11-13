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
        image.pixels().filter(|p| close(p)).count()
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
    assert_eq!(
        route_pixels(&mut h, "z2"),
        0,
        "belum ada yang disorot, jadi belum boleh ada vermilion"
    );
    for (name, appearance) in [
        ("z2-gelap", WindowAppearance::Dark),
        ("z2-terang", WindowAppearance::Light),
    ] {
        h.view(|v, cx| v.set_appearance(Some(appearance), cx));
        h.shot(name, [0, 0, 0]);
    }

    // Cmd-4 lewat keymap: semua terbuka sampai kode.
    h.cx.simulate_keystrokes(h.any(), "cmd-4");
    assert_eq!(h.view(|v, _| v.level()), Some(4));
    h.shot("z4", [0, 0, 0]);

    // Menyorot alur: panah dan nomor langkahnya menyala.
    let flow = h.view(|v, _| v.scene().unwrap().flows[0].id.clone());
    h.view(|v, cx| v.toggle_flow(&flow, cx));
    assert!(h.view(|v, _| !v.scene().unwrap().badges.is_empty()));
    assert!(
        route_pixels(&mut h, "alur") > 200,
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
    std::fs::remove_dir_all(&dir).ok();
    assert!(seen, "perubahan file di disk tidak sampai ke peta");

    println!("jendela: semua pemeriksaan lulus");
}
