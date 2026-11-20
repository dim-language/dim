//! Edit lewat peta untuk dim: perubahan pada teks sumber `.dim` yang dibuat app, bukan diketik.
//!
//! [`ops`] merencanakan satu edit (menambah, mengganti nama, memindah, menghapus elemen dan relasi) dari
//! teks versi valid terakhir dan modelnya, lalu memeriksanya dengan compiler. [`text`] berisi bagian-bagian
//! kecilnya, dan juga dipakai untuk menjaga `import` saat file proyek berubah. Dipakai editor Exact
//! (`apps/editor`).

pub mod ops;
pub mod text;

pub use ops::{Base, Plan, carry, child_kinds, within};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Localized {
    pub en: String,
    pub id: String,
}

impl Localized {
    pub fn new(en: impl Into<String>, id: impl Into<String>) -> Self {
        Self {
            en: en.into(),
            id: id.into(),
        }
    }

    pub fn for_language(&self, language: &str) -> &str {
        if language == "id" { &self.id } else { &self.en }
    }
}
