//! Palet app Mac: warna yang sama dengan `apps/web-editor/src/styles/tokens.css`.
//! Editor web memakai warna tembus di atas kaca buram; di sini nilainya sudah dikomposisikan
//! jadi warna solid (di atas permukaan panel atau kanvas), karena panel app ini tidak buram.

use gpui::{Hsla, WindowAppearance, rgb, rgb_to_hsla};

#[derive(Clone, Copy)]
pub struct Theme {
    /// Kanvas.
    pub paper: Hsla,
    /// Panel mengambang.
    pub surface: Hsla,
    pub ink: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    /// Garis rambut: tepi panel dan pemisah.
    pub rule: Hsla,
    /// Latar hover.
    pub fill: Hsla,
    /// Latar tombol yang sedang aktif.
    pub hover: Hsla,
    /// Vermilion: hanya untuk yang sedang dilihat (panah dan alur yang disorot).
    pub route: Hsla,
    /// Teks di atas vermilion.
    pub on_route: Hsla,
    pub error: Hsla,
    pub place_bg: Hsla,
    pub place_border: Hsla,
    pub region_bg: Hsla,
    pub region_border: Hsla,
    pub edge: Hsla,
}

fn hex(color: u32) -> Hsla {
    rgb_to_hsla(rgb(color))
}

pub const FONT_UI: &str = ".SystemUIFont";
pub const FONT_MONO: &str = "Menlo";

impl Theme {
    pub fn for_appearance(appearance: WindowAppearance) -> Theme {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Theme::dark(),
            WindowAppearance::Light | WindowAppearance::VibrantLight => Theme::light(),
        }
    }

    fn light() -> Theme {
        Theme {
            paper: hex(0xf2f2f4),
            surface: hex(0xffffff),
            ink: hex(0x1d1d1f),
            text: hex(0x1d1d1f),
            muted: hex(0x5f5f66),
            rule: hex(0xe8e8e8),
            fill: hex(0xefeff0),
            hover: hex(0xe4e4e6),
            route: hex(0xa8380a),
            on_route: hex(0xffffff),
            error: hex(0xb3261e),
            place_bg: hex(0xffffff),
            place_border: hex(0xdadadc),
            region_bg: hex(0xeaeaeb),
            region_border: hex(0xe2e2e4),
            edge: hex(0x808088),
        }
    }

    fn dark() -> Theme {
        Theme {
            paper: hex(0x161618),
            surface: hex(0x2a2a2d),
            ink: hex(0xf5f5f7),
            text: hex(0xf5f5f7),
            muted: hex(0xb4b4bb),
            rule: hex(0x3f3f42),
            fill: hex(0x3c3c41),
            hover: hex(0x45454b),
            route: hex(0xff8f6b),
            on_route: hex(0x1d1d1f),
            error: hex(0xff9d94),
            place_bg: hex(0x2a2a2d),
            place_border: hex(0x3f3f42),
            region_bg: hex(0x1f1f21),
            region_border: hex(0x2c2c2e),
            edge: hex(0x77777e),
        }
    }
}
