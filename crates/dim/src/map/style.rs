//! Tampilan elemen dari `style` di `dim.config` (SPEC §5.6): ikon dan latar. Model tidak bisa mengatur tampilan
//! elemennya sendiri, dan elemen `external` selalu digambar dengan garis putus-putus oleh tampilan.

use serde::Serialize;

use crate::model::{Background, Element, Icon, Model, StyleSelector};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Appearance {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<Icon>,
    pub background: Background,
}

impl Default for Appearance {
    fn default() -> Self {
        Appearance {
            icon: None,
            background: Background::Neutral,
        }
    }
}

/// Tampilan untuk elemen ber-`keyword` (`container`, `class`, `node`, ...) dengan `role` dan `tags`.
/// Urutan: `kind`, lalu `role`, lalu `tag`; antar tag, yang dideklarasikan terakhir di `dim.config` menang.
pub fn appearance_of(model: &Model, keyword: &str, role: Option<&str>, tags: &[String]) -> Appearance {
    let mut out = Appearance::default();
    let styles = &model.config.styles;
    let mut apply = |want: &dyn Fn(&StyleSelector) -> bool| {
        for s in styles.iter().filter(|s| want(&s.selector)) {
            if let Some(icon) = s.icon {
                out.icon = Some(icon);
            }
            if let Some(background) = s.background {
                out.background = background;
            }
        }
    };
    apply(&|s| matches!(s, StyleSelector::Kind(k) if k == keyword));
    if let Some(role) = role {
        apply(&|s| matches!(s, StyleSelector::Role(r) if r == role));
    }
    for tag in model.config.tags.iter().filter(|t| tags.contains(&t.id)) {
        apply(&|s| matches!(s, StyleSelector::Tag(t) if *t == tag.id));
    }
    out
}

pub fn appearance(model: &Model, element: &Element) -> Appearance {
    let role = match element {
        Element::Container(c) => Some(c.role.as_str()),
        _ => None,
    };
    appearance_of(model, element.keyword(), role, &element.base().tags)
}
