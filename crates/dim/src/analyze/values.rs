//! Pembaca nilai properti dan member. Setiap fungsi melaporkan bentuk yang salah (E207, kecuali disebut lain)
//! dan mengembalikan `None`, supaya pemanggil cukup melewati properti itu.

use crate::i18n::tr;
use serde_json::{Map, Value as Json};

use crate::ast::{Ident, Path, Prop, Text, TypeExpr, Value, is_camel_case, is_reserved, suggest_camel_case};
use crate::diag::{Diagnostic, Span};
use crate::literal;

use super::Analyzer;

pub(crate) fn err(diags: &mut Vec<Diagnostic>, code: &'static str, span: Span, msg: crate::i18n::Localized) {
    diags.push(Diagnostic::error(code, span, msg));
}

/// Kata tunggal: path satu segmen tanpa `::` atau `this`, termasuk keyword dan nama tipe primitif.
pub(crate) fn word(v: &Value) -> Option<(&str, Span)> {
    match v {
        Value::Type(TypeExpr::Primitive(i)) => Some((&i.name, i.span)),
        Value::Type(TypeExpr::Named(p)) => p.word().map(|w| (w, p.span)),
        _ => None,
    }
}

pub(crate) fn path(v: &Value) -> Option<&Path> {
    match v {
        Value::Type(TypeExpr::Named(p)) => Some(p),
        _ => None,
    }
}

pub(crate) fn text(v: &Value) -> Option<&Text> {
    match v {
        Value::Text(t) => Some(t),
        _ => None,
    }
}

fn plain(p: &Prop, diags: &mut Vec<Diagnostic>) -> bool {
    if let Some(b) = &p.block {
        err(
            diags,
            "E207",
            b.span,
            tr(
                format!("`{}` doesn't take a block", p.key.name),
                format!("`{}` tidak memakai blok", p.key.name),
            ),
        );
        return false;
    }
    if let Some(j) = &p.json {
        err(
            diags,
            "E207",
            j.span,
            tr(
                format!("`{}` doesn't take a block", p.key.name),
                format!("`{}` tidak memakai blok", p.key.name),
            ),
        );
        return false;
    }
    true
}

/// Tepat satu string. String multi-baris hanya boleh untuk `description` (SPEC §3.7).
pub(crate) fn one_text<'a>(p: &'a Prop, diags: &mut Vec<Diagnostic>) -> Option<&'a Text> {
    if !plain(p, diags) {
        return None;
    }
    match p.values.as_slice() {
        [Value::Text(t)] => {
            if t.multiline && p.key.name != "description" {
                err(
                    diags,
                    "E207",
                    t.span,
                    tr(
                        "multiline strings are only allowed for `description`",
                        "string multi-baris hanya boleh untuk `description`",
                    ),
                );
                return None;
            }
            Some(t)
        }
        _ => {
            err(
                diags,
                "E207",
                p.span,
                tr(
                    format!("`{}` takes exactly one string", p.key.name),
                    format!("`{}` butuh tepat satu string", p.key.name),
                ),
            );
            None
        }
    }
}

/// Tepat satu kata.
pub(crate) fn one_word<'a>(p: &'a Prop, diags: &mut Vec<Diagnostic>, what: &str) -> Option<(&'a str, Span)> {
    if !plain(p, diags) {
        return None;
    }
    match p.values.as_slice() {
        [v] if word(v).is_some() => word(v),
        _ => {
            err(
                diags,
                "E207",
                p.span,
                tr(
                    format!("`{}` takes exactly one {}", p.key.name, en_word(what)),
                    format!("`{}` butuh tepat satu {what}", p.key.name),
                ),
            );
            None
        }
    }
}

/// Satu kata atau lebih, tanpa duplikat.
pub(crate) fn words<'a>(p: &'a Prop, diags: &mut Vec<Diagnostic>, what: &str) -> Option<Vec<(&'a str, Span)>> {
    if !plain(p, diags) {
        return None;
    }
    let mut out: Vec<(&str, Span)> = Vec::new();
    for v in &p.values {
        let Some((w, span)) = word(v) else {
            err(
                diags,
                "E207",
                v.span(),
                tr(
                    format!("`{}` takes {}", p.key.name, en_word(what)),
                    format!("`{}` butuh {what}", p.key.name),
                ),
            );
            return None;
        };
        if out.iter().any(|(o, _)| *o == w) {
            err(
                diags,
                "E207",
                span,
                tr(
                    format!("`{w}` is written twice in `{}`", p.key.name),
                    format!("`{w}` ditulis dua kali di `{}`", p.key.name),
                ),
            );
            continue;
        }
        out.push((w, span));
    }
    if out.is_empty() {
        err(
            diags,
            "E207",
            p.span,
            tr(
                format!("`{}` takes at least one {}", p.key.name, en_word(what)),
                format!("`{}` butuh minimal satu {what}", p.key.name),
            ),
        );
        return None;
    }
    Some(out)
}

/// Flag: properti tanpa nilai.
pub(crate) fn flag(p: &Prop, diags: &mut Vec<Diagnostic>) -> bool {
    if !plain(p, diags) {
        return false;
    }
    if let Some(v) = p.values.first() {
        err(
            diags,
            "E207",
            v.span(),
            tr(
                format!("`{}` is a flag and takes no value", p.key.name),
                format!("`{}` adalah flag dan tidak punya nilai", p.key.name),
            ),
        );
        return false;
    }
    true
}

pub(crate) fn one_int(p: &Prop, diags: &mut Vec<Diagnostic>) -> Option<(u32, Span)> {
    if !plain(p, diags) {
        return None;
    }
    match p.values.as_slice() {
        [Value::Int(n, s)] => Some((*n, *s)),
        _ => {
            err(
                diags,
                "E207",
                p.span,
                tr(
                    format!("`{}` takes exactly one integer", p.key.name),
                    format!("`{}` butuh tepat satu bilangan bulat", p.key.name),
                ),
            );
            None
        }
    }
}

/// Id camelCase yang bukan keyword (SPEC §3.4, §3.5), untuk id yang tidak dibaca lewat `ident()` parser.
pub(crate) fn check_id(name: &str, span: Span, diags: &mut Vec<Diagnostic>) -> bool {
    if is_reserved(name) {
        err(
            diags,
            "E003",
            span,
            tr(
                format!("`{name}` is a keyword and can't be used as an id"),
                format!("`{name}` adalah keyword dan tidak bisa dipakai sebagai id"),
            ),
        );
        false
    } else if !is_camel_case(name) {
        let hint = suggest_camel_case(name);
        err(
            diags,
            "E005",
            span,
            tr(
                format!("id `{name}` must be camelCase, e.g. `{hint}`"),
                format!("id `{name}` harus ditulis camelCase, mis. `{hint}`"),
            ),
        );
        false
    } else {
        true
    }
}

/// Id sebagai [`Ident`] dari satu nilai kata.
pub(crate) fn ident(v: &Value) -> Option<Ident> {
    word(v).map(|(w, span)| Ident {
        name: w.to_string(),
        span,
    })
}

/// Nama properti bahasa, yang tidak boleh dipakai sebagai key teratas `meta` (SPEC §6.8).
fn is_language_property(key: &str) -> bool {
    crate::ast::PROPERTY_KEYWORDS.contains(&key) || key == "tech"
}

/// Isi `meta`: satu objek JSON dengan key teratas camelCase (SPEC §6.8, E009).
pub(crate) fn meta(p: &Prop, diags: &mut Vec<Diagnostic>) -> Option<Map<String, Json>> {
    let Some(json) = &p.json else {
        err(
            diags,
            "E009",
            p.span,
            tr(
                "`meta` takes one JSON object: `meta { \"key\": value }`",
                "`meta` butuh satu objek JSON: `meta { \"key\": nilai }`",
            ),
        );
        return None;
    };
    let parsed: Json = match serde_json::from_str(&json.value) {
        Ok(v) => v,
        Err(e) => {
            err(
                diags,
                "E009",
                json.span,
                tr(
                    format!("the content of `meta` isn't valid JSON: {e}"),
                    format!("isi `meta` bukan JSON yang valid: {e}"),
                ),
            );
            return None;
        }
    };
    let Json::Object(map) = parsed else {
        err(
            diags,
            "E009",
            json.span,
            tr(
                "the content of `meta` must be one JSON object",
                "isi `meta` harus satu objek JSON",
            ),
        );
        return None;
    };
    let mut ok = true;
    for key in map.keys() {
        if !is_camel_case(key) {
            let hint = suggest_camel_case(key);
            err(
                diags,
                "E009",
                json.span,
                tr(
                    format!("`meta` key `{key}` must be camelCase, e.g. `{hint}`"),
                    format!("key `meta` `{key}` harus camelCase, mis. `{hint}`"),
                ),
            );
            ok = false;
        } else if is_language_property(key) {
            err(
                diags,
                "E009",
                json.span,
                tr(
                    format!("`meta` key `{key}` matches a language property name; write it as the `{key}` property"),
                    format!("key `meta` `{key}` sama dengan nama properti bahasa; tulis sebagai properti `{key}`"),
                ),
            );
            ok = false;
        }
    }
    ok.then_some(map)
}

/// Kata dalam pesan "butuh …" dalam bahasa Inggris.
pub(crate) fn en_word(what: &str) -> &str {
    match what {
        "nama" => "name",
        "nilai" => "value",
        "paradigma" => "paradigm",
        other => other,
    }
}

pub(super) fn type_value(v: &Value) -> Option<&TypeExpr> {
    match v {
        Value::Type(t) => Some(t),
        _ => None,
    }
}

impl Analyzer<'_> {
    pub(in crate::analyze) fn checked(
        &mut self,
        t: &crate::ast::Text,
        check: fn(&str) -> literal::Check,
    ) -> Option<String> {
        match check(&t.value) {
            Ok(()) => Some(t.value.clone()),
            Err(e) => {
                self.error(
                    "E007",
                    t.span,
                    tr(
                        format!("`{}` isn't {}", t.value, e.en),
                        format!("`{}` bukan {}", t.value, e.id),
                    ),
                );
                None
            }
        }
    }
}
