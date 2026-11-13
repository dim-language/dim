//! Palet "peta cetak": nilai yang sama dengan `apps/web-editor/src/styles/tokens.css`.

use gpui::{Hsla, WindowAppearance, rgb, rgb_to_hsla};

#[derive(Clone, Copy)]
pub struct Theme {
    pub paper: Hsla,
    pub surface: Hsla,
    pub ink: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub rule: Hsla,
    pub hover: Hsla,
    /// Vermilion: hanya untuk yang sedang dilihat (panah dan alur yang disorot).
    pub route: Hsla,
    pub error: Hsla,
    pub place_bg: Hsla,
    pub place_border: Hsla,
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
            paper: hex(0xf5f1e6),
            surface: hex(0xfaf7ef),
            ink: hex(0x15232b),
            text: hex(0x2c3a41),
            muted: hex(0x4f5a5e),
            rule: hex(0xcfc6b0),
            hover: hex(0xece5d3),
            route: hex(0xb23a16),
            error: hex(0x9e1b3f),
            place_bg: hex(0xfaf7ef),
            place_border: hex(0x4f5a5e),
            region_border: hex(0x8a8f86),
            edge: hex(0x6c736c),
        }
    }

    fn dark() -> Theme {
        Theme {
            paper: hex(0x10181d),
            surface: hex(0x18232a),
            ink: hex(0xf7f3e8),
            text: hex(0xcfcbbe),
            muted: hex(0x8e9893),
            rule: hex(0x26333b),
            hover: hex(0x22303a),
            route: hex(0xf0997a),
            error: hex(0xff9cb4),
            place_bg: hex(0x18232a),
            place_border: hex(0x8e9893),
            region_border: hex(0x5e6b70),
            edge: hex(0x8e9893),
        }
    }
}
