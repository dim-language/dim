//! Bahasa teks untuk pengguna. SDK hanya menulis dua bahasa: Indonesia dan Inggris.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Lang {
    Id,
    #[default]
    En,
}

impl Lang {
    /// `"id"` berarti bahasa Indonesia; selain itu bahasa Inggris.
    pub fn parse(code: &str) -> Self {
        if code == "id" { Lang::Id } else { Lang::En }
    }

    /// Pilih teks sesuai bahasa.
    pub fn pick<T>(self, id: T, en: T) -> T {
        match self {
            Lang::Id => id,
            Lang::En => en,
        }
    }
}

/// Satu pesan dalam dua bahasa, untuk teks yang dipilih belakangan (misalnya label undo).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Localized {
    pub en: String,
    pub id: String,
}

/// Pesan dua bahasa: Inggris lalu Indonesia. Dipakai di semua diagnostik compiler.
pub fn tr(en: impl Into<String>, id: impl Into<String>) -> Localized {
    Localized::new(en, id)
}

impl Localized {
    pub fn new(en: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            id: id.into(),
        }
    }

    pub fn get(&self, lang: Lang) -> &str {
        lang.pick(&self.id, &self.en)
    }

    pub fn for_language(&self, language: &str) -> &str {
        self.get(Lang::parse(language))
    }
}
