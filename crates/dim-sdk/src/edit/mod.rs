//! Edit lewat peta untuk dim: perubahan pada teks sumber `.dim` yang dibuat app, bukan diketik.
//!
//! [`ops`] merencanakan satu edit (menambah, mengganti nama, memindah, menghapus elemen dan relasi) dari
//! teks versi valid terakhir dan modelnya, lalu memeriksanya dengan compiler. [`text`] berisi bagian-bagian
//! kecilnya, dan juga dipakai untuk menjaga `import` saat file proyek berubah. Dipakai editor Exact
//! (`apps/editor`).

pub mod ops;
pub mod text;

pub use ops::{Base, Plan, carry, child_kinds, relation_ops};

use crate::{i18n::Localized, model::Op};

/// A single map edit, independent of the host's wire format.
#[derive(Debug, PartialEq)]
pub enum EditCommand<'a> {
    Add {
        parent: Option<&'a str>,
        kind: &'a str,
        name: &'a str,
    },
    Rename {
        id: &'a str,
        name: &'a str,
    },
    Move {
        id: &'a str,
        target: &'a str,
    },
    Delete {
        id: &'a str,
    },
    Relate {
        from: &'a str,
        to: &'a str,
        op: Op,
        label: &'a str,
    },
    Relabel {
        relation: &'a str,
        label: &'a str,
    },
    Unrelate {
        relation: &'a str,
    },
}

impl EditCommand<'_> {
    pub fn plan(self, base: &Base<'_>) -> Result<Plan, Localized> {
        match self {
            Self::Add { parent, kind, name } => base.add_element(parent, kind, name),
            Self::Rename { id, name } => base.rename_element(id, name),
            Self::Move { id, target } => base.move_element(id, target),
            Self::Delete { id } => base.delete_element(id),
            Self::Relate { from, to, op, label } => base.add_relation(from, to, op, label),
            Self::Relabel { relation, label } => base.relabel_relation(relation, label),
            Self::Unrelate { relation } => base.delete_relation(relation),
        }
    }
}
