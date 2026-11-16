//! Atribut dan aturan level kode (SPEC §6.4).

use std::collections::HashSet;

use super::Analyzer;
use crate::ast::{Attribute, Value};
use crate::code::{self, DOCUMENTED_FORMS, KNOWN_FORMS, REPEATABLE, TYPE_FORMS, TypeDoc, VISIBILITIES};

impl Analyzer<'_, '_> {
    /// Atribut detail kode (spesifikasi §6.4). Kecocokan dengan `form` dicek di `finish_code`.
    pub(super) fn code_attr(&mut self, node: usize, a: &Attribute, block_seen: &mut HashSet<String>) {
        let key = a.key.name.as_str();
        if !REPEATABLE.contains(&key) && !self.first_write(node, a, block_seen) {
            return;
        }
        self.nodes[node].code_attrs.push(key, a.key.span);
        match key {
            "form" => {
                if let Some(v) = self.one_ident(a) {
                    if !KNOWN_FORMS.contains(&v.name.as_str()) {
                        self.warning(
                            "W004",
                            v.span,
                            format!("form `{}` tidak dikenal (dikenal: {})", v.name, KNOWN_FORMS.join(", ")),
                        );
                    }
                    self.nodes[node].code.form = Some(v.name);
                }
            }
            "visibility" => {
                if let Some(v) = self.one_ident(a) {
                    if VISIBILITIES.contains(&v.name.as_str()) {
                        self.nodes[node].code.visibility = Some(v.name);
                    } else {
                        self.error(
                            "E032",
                            v.span,
                            format!("visibility harus salah satu dari: {}", VISIBILITIES.join(", ")),
                        );
                    }
                }
            }
            "static" => {
                if self.flag(a) {
                    self.nodes[node].code.is_static = true;
                }
            }
            "abstract" => {
                if self.flag(a) {
                    self.nodes[node].code.is_abstract = true;
                }
            }
            "async" => {
                if self.flag(a) {
                    self.nodes[node].code.is_async = true;
                }
            }
            "type" => {
                if let Some(v) = self.one_string(a) {
                    self.nodes[node].code.ty = Some(v);
                }
            }
            "param" => match code::parse_param(a) {
                Ok(p) => {
                    self.nodes[node].http.params.push((p.name.clone(), a.span));
                    let params = &mut self.nodes[node].code.params;
                    match params.iter().position(|x| x.name == p.name) {
                        // Di file amends, param dengan nama sama menggantikan yang lama.
                        Some(i) if self.amends => params[i] = p,
                        Some(_) => self.error(
                            "E036",
                            a.span,
                            format!("parameter `{}` ditulis lebih dari sekali", p.name),
                        ),
                        None => params.push(p),
                    }
                }
                Err(d) => self.diags.push(d),
            },
            "returns" => match code::parse_type_doc(a) {
                Ok(t) => self.nodes[node].code.returns = Some(t),
                Err(d) => self.diags.push(d),
            },
            "throws" => {
                // Bentuk `throws <status>` hanya sah untuk endpoint; dicek di `finish_code`
                // karena `form` boleh ditulis setelahnya.
                let (t, status) = match a.values.as_slice() {
                    [Value::Int(n), rest @ ..] if matches!(rest, [] | [Value::Str(_)]) => {
                        let description = match rest {
                            [Value::Str(d)] => Some(d.value.clone()),
                            _ => None,
                        };
                        let t = TypeDoc {
                            ty: n.value.to_string(),
                            description,
                        };
                        (t, Some((n.value, n.span)))
                    }
                    _ => match code::parse_type_doc(a) {
                        Ok(t) => (t, None),
                        Err(_) => {
                            return self.error(
                                "E032",
                                a.span,
                                "`throws` ditulis `throws \"<tipe>\" [\"<keterangan>\"]`, atau `throws <status> [\"<keterangan>\"]` untuk endpoint",
                            );
                        }
                    },
                };
                self.nodes[node].http.throws.push((a.span, status));
                let throws = &mut self.nodes[node].code.throws;
                match throws.iter().position(|x| x.ty == t.ty) {
                    Some(i) if self.amends => throws[i] = t,
                    _ => throws.push(t),
                }
            }
            _ => unreachable!(),
        }
    }

    /// Pengecekan yang butuh seluruh isi elemen `code` sudah dibaca.
    pub(super) fn finish_code(&mut self, idx: usize) {
        let form = self.nodes[idx].code.form.clone();
        let used = std::mem::take(&mut self.nodes[idx].code_attrs.used);

        // E031: atribut yang tidak cocok dengan form.
        if let Some(form) = &form {
            for (key, span) in &used {
                if let Some(allowed) = code::allowed_forms(key)
                    && KNOWN_FORMS.contains(&form.as_str())
                    && !allowed.contains(&form.as_str())
                {
                    self.error(
                        "E031",
                        *span,
                        format!(
                            "atribut `{key}` tidak berlaku untuk `form {form}` (berlaku untuk: {})",
                            allowed.join(", ")
                        ),
                    );
                }
            }
        }

        let Some(form) = form else { return };

        if form == "endpoint" {
            self.finish_endpoint(idx);
        } else if KNOWN_FORMS.contains(&form.as_str()) {
            self.reject_status_throws(idx, &form);
        }

        // W020: unit kode yang dipakai pihak lain wajib menjelaskan dirinya.
        if DOCUMENTED_FORMS.contains(&form.as_str()) && self.nodes[idx].description.is_none() {
            self.warning(
                "W020",
                self.nodes[idx].id_span,
                format!(
                    "`{}` (`form {form}`) belum punya `description`; jelaskan apa tugasnya supaya manusia dan AI tidak menebak",
                    self.nodes[idx].path
                ),
            );
        }

        // W021: method/field di luar tipe yang bisa menampungnya.
        if matches!(form.as_str(), "method" | "field") {
            let parent_form = self.nodes[idx].parent.and_then(|p| self.nodes[p].code.form.clone());
            let ok = match form.as_str() {
                "method" => parent_form.as_deref().is_some_and(|f| TYPE_FORMS.contains(&f)),
                _ => parent_form
                    .as_deref()
                    .is_some_and(|f| TYPE_FORMS.contains(&f) || f == "module"),
            };
            if !ok {
                let wanted = if form == "method" {
                    "class, interface, struct, enum, atau trait"
                } else {
                    "class, interface, struct, enum, trait, atau module"
                };
                self.warning(
                    "W021",
                    self.nodes[idx].id_span,
                    format!("`form {form}` sebaiknya berada di dalam `code` dengan form {wanted}"),
                );
            }
        }
    }
}
