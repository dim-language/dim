//! Detail level kode (spesifikasi §6.4): bentuk elemen, parameter, nilai kembali, dan
//! keterangan yang dipakai editor untuk menggambar class diagram dan call graph.

use serde::{Deserialize, Serialize};

use crate::ast::{Attribute, Value};
use crate::diag::Diagnostic;
use crate::http::{ENDPOINT_ATTRS, HttpDetail};

pub const KNOWN_FORMS: &[&str] = &[
    "module",
    "class",
    "interface",
    "struct",
    "enum",
    "trait",
    "function",
    "method",
    "field",
    "endpoint",
];
/// Semua form yang dikenal selain `endpoint`; atribut level bahasa pemrograman berlaku di sini.
const NON_ENDPOINT_FORMS: &[&str] = &[
    "module",
    "class",
    "interface",
    "struct",
    "enum",
    "trait",
    "function",
    "method",
    "field",
];
pub const VISIBILITIES: &[&str] = &["public", "private", "protected", "internal"];

/// Atribut yang hanya berlaku untuk elemen `code`.
pub const CODE_ATTRS: &[&str] = &[
    "form",
    "visibility",
    "static",
    "abstract",
    "async",
    "type",
    "param",
    "returns",
    "throws",
];
/// Atribut kode yang boleh ditulis lebih dari sekali.
pub const REPEATABLE: &[&str] = &["param", "throws"];

/// Bentuk yang wajib punya `description` (W020): unit yang dipanggil atau dipakai orang lain.
pub const DOCUMENTED_FORMS: &[&str] = &[
    "class",
    "interface",
    "struct",
    "enum",
    "trait",
    "function",
    "method",
    "endpoint",
];
/// Bentuk yang bisa menampung method/field.
pub const TYPE_FORMS: &[&str] = &["class", "interface", "struct", "enum", "trait"];

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq)]
#[serde(default)]
pub struct CodeDetail {
    pub form: Option<String>,
    pub visibility: Option<String>,
    #[serde(rename = "static")]
    pub is_static: bool,
    #[serde(rename = "abstract")]
    pub is_abstract: bool,
    #[serde(rename = "async")]
    pub is_async: bool,
    /// Tipe sebuah `field`.
    #[serde(rename = "type")]
    pub ty: Option<String>,
    #[serde(rename = "typeRefs")]
    pub type_refs: Vec<String>,
    /// Parameter function/method, atau parameter konstruktor untuk class/struct.
    pub params: Vec<Param>,
    pub returns: Option<TypeDoc>,
    /// Untuk `form endpoint`, `type` berisi status HTTP sebagai string (`"404"`).
    pub throws: Vec<TypeDoc>,
    /// Kontrak endpoint setelah pewarisan (spesifikasi §13.6); `null` untuk form lain.
    pub http: Option<HttpDetail>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct Param {
    pub name: String,
    #[serde(rename = "type")]
    pub ty: String,
    pub description: Option<String>,
    #[serde(default)]
    pub refs: Vec<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct TypeDoc {
    #[serde(rename = "type")]
    pub ty: String,
    pub description: Option<String>,
    #[serde(default)]
    pub refs: Vec<String>,
}

/// `param <nama> "<tipe>" ["<keterangan>"]`
pub fn parse_param(a: &Attribute) -> Result<Param, Diagnostic> {
    match a.values.as_slice() {
        [Value::Ident(name), Value::Str(ty)] => Ok(Param {
            name: name.name.clone(),
            ty: ty.value.clone(),
            description: None,
            refs: Vec::new(),
        }),
        [Value::Ident(name), Value::Str(ty), Value::Str(desc)] => Ok(Param {
            name: name.name.clone(),
            ty: ty.value.clone(),
            description: Some(desc.value.clone()),
            refs: Vec::new(),
        }),
        _ => Err(Diagnostic::error(
            "E032",
            a.span,
            "`param` ditulis `param <nama> \"<tipe>\" [\"<keterangan>\"]`, nama tanpa kutip",
        )),
    }
}

/// `returns "<tipe>" ["<keterangan>"]` dan `throws "<tipe>" ["<keterangan>"]`
pub fn parse_type_doc(a: &Attribute) -> Result<TypeDoc, Diagnostic> {
    match a.values.as_slice() {
        [Value::Str(ty)] => Ok(TypeDoc {
            ty: ty.value.clone(),
            description: None,
            refs: Vec::new(),
        }),
        [Value::Str(ty), Value::Str(desc)] => Ok(TypeDoc {
            ty: ty.value.clone(),
            description: Some(desc.value.clone()),
            refs: Vec::new(),
        }),
        _ => Err(Diagnostic::error(
            "E032",
            a.span,
            format!("`{0}` ditulis `{0} \"<tipe>\" [\"<keterangan>\"]`", a.key.name),
        )),
    }
}

/// Bentuk apa saja yang boleh memakai atribut kode tertentu (spesifikasi §6.4).
/// `None` berarti berlaku untuk semua bentuk.
pub fn allowed_forms(key: &str) -> Option<&'static [&'static str]> {
    match key {
        "param" => Some(&["function", "method", "class", "struct", "endpoint"]),
        "returns" | "throws" => Some(&["function", "method", "endpoint"]),
        "async" => Some(&["function", "method"]),
        "type" => Some(&["field"]),
        "abstract" => Some(&["class", "method"]),
        "static" => Some(&["function", "method", "field"]),
        // Endpoint hanya memakai atributnya sendiri (spesifikasi §13.2).
        "visibility" | "tech" | "shape" | "external" => Some(NON_ENDPOINT_FORMS),
        k if ENDPOINT_ATTRS.contains(&k) => Some(&["endpoint"]),
        "auth" | "rate" => Some(&["module", "class", "endpoint"]),
        "prefix" => Some(&["module", "class"]),
        _ => None,
    }
}
