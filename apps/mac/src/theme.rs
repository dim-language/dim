//! Palet app Mac: warna yang sama dengan `apps/web-editor/src/styles/tokens.css`.
//! Editor web memakai warna tembus di atas kaca buram; di sini nilainya sudah dikomposisikan
//! jadi warna solid (di atas permukaan panel atau kanvas), karena panel app ini tidak buram.

use gpui::{Hsla, WindowAppearance, rgb, rgb_to_hsla};

use crate::syntax::Class;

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
    /// Latar teks yang dipilih di editor kode: vermilion tipis, sama dengan editor web.
    pub selection: Hsla,
    // Warna sintaks, sama dengan `--code-*` di editor web.
    pub code_muted: Hsla,
    pub code_kind: Hsla,
    pub code_string: Hsla,
    pub code_constant: Hsla,
    pub code_property: Hsla,
}

fn hex(color: u32) -> Hsla {
    rgb_to_hsla(rgb(color))
}

fn tint(color: u32, alpha: f32) -> Hsla {
    let mut color = hex(color);
    color.alpha = alpha;
    color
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

    /// Warna satu kelas token di editor kode, dan apakah ditulis tebal.
    pub fn code(&self, class: Class) -> (Hsla, bool) {
        match class {
            Class::Comment => (self.code_muted, false),
            Class::String => (self.code_string, false),
            Class::Kind | Class::Keyword => (self.code_kind, true),
            Class::Definition => (self.ink, true),
            Class::Route => (self.route, true),
            Class::Label | Class::Invalid => (self.route, false),
            Class::Attribute => (self.code_property, false),
            Class::Constant => (self.code_constant, false),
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
            selection: tint(0xa8380a, 0.16),
            code_muted: hex(0x5a6673),
            code_kind: hex(0x9b2393),
            code_string: hex(0xb3261e),
            code_constant: hex(0x1c6b8a),
            code_property: hex(0x326d74),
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
            selection: tint(0xff8f6b, 0.24),
            code_muted: hex(0x98a4b0),
            code_kind: hex(0xff7ab2),
            code_string: hex(0xff8170),
            code_constant: hex(0x6bdfff),
            code_property: hex(0x78c2b3),
        }
    }
}
