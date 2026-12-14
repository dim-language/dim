mod builder;
pub(crate) mod model;
mod rules;
mod source;

use crate::resolution::SymbolTable;
pub(crate) use builder::build;
pub(crate) use rules::{ElementReader, Info, is_required};

/// Informasi elemen sejajar dengan indeks simbol, termasuk slot untuk elemen yang dihapus.
#[derive(Clone, Copy)]
pub(crate) struct ElementTree<'a> {
    pub symbols: &'a SymbolTable,
    pub info: &'a [Info],
}
