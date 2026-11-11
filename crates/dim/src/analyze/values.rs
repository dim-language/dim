//! Membaca nilai atribut dengan bentuk yang diharapkan; salah bentuk adalah E032.

use super::Analyzer;
use crate::ast::{Attribute, Ident, Value};

impl Analyzer<'_, '_> {
    pub(super) fn one_string(&mut self, a: &Attribute) -> Option<String> {
        match a.values.as_slice() {
            [Value::Str(s)] => Some(s.value.clone()),
            _ => {
                self.error(
                    "E032",
                    a.span,
                    format!("atribut `{}` butuh tepat satu string", a.key.name),
                );
                None
            }
        }
    }

    pub(super) fn one_ident(&mut self, a: &Attribute) -> Option<Ident> {
        match a.values.as_slice() {
            [Value::Ident(i)] => Some(i.clone()),
            _ => {
                self.error(
                    "E032",
                    a.span,
                    format!(
                        "atribut `{}` butuh tepat satu nilai berupa nama (tanpa kutip)",
                        a.key.name
                    ),
                );
                None
            }
        }
    }

    pub(super) fn strings(&mut self, a: &Attribute) -> Option<Vec<String>> {
        let all: Option<Vec<String>> = a
            .values
            .iter()
            .map(|v| {
                if let Value::Str(s) = v {
                    Some(s.value.clone())
                } else {
                    None
                }
            })
            .collect();
        match all {
            Some(v) if !v.is_empty() => Some(v),
            _ => {
                self.error(
                    "E032",
                    a.span,
                    format!("atribut `{}` butuh satu atau lebih string", a.key.name),
                );
                None
            }
        }
    }

    pub(super) fn flag(&mut self, a: &Attribute) -> bool {
        if a.values.is_empty() {
            true
        } else {
            self.error(
                "E032",
                a.span,
                format!("atribut `{}` adalah flag dan tidak menerima nilai", a.key.name),
            );
            false
        }
    }
}
