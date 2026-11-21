//! Kotak peta beserta teksnya: nama, jenis, teknologi atau signature, dan baris kartu class diagram.
//! Isi peta lengkap untuk satu keadaan disusun di [`crate::map::view`].

use serde::Serialize;

use crate::i18n::Lang;
use crate::map::layout::MapBox;
use crate::map::text;
use crate::map::tree::Tree;
use crate::model::Node;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum BoxKind {
    /// Elemen tertutup. `opens`: punya isi, jadi bisa dibuka.
    Place { opens: bool },
    /// Elemen terbuka yang membungkus anaknya.
    Region,
    /// Tipe kode terbuka, digambar sebagai kartu class diagram.
    Card,
    /// Baris field atau method di dalam kartu.
    Member,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SceneBox {
    pub rect: MapBox,
    pub kind: BoxKind,
    /// Nama elemen; untuk baris kartu: signature gaya UML.
    pub text: String,
    /// Jenis elemen dalam bahasa yang diminta ("Sistem", "class", "External System").
    pub kind_label: String,
    /// Deskripsi elemen, untuk tooltip.
    pub description: Option<String>,
    /// Teknologi atau ringkasan kontrak.
    pub detail: Option<String>,
    /// Simbol visibilitas UML untuk baris kartu (`+`, `−`, `#`, `~`).
    pub visibility: Option<&'static str>,
    /// Visibilitas yang ditulis (`public`, `private`, ...), untuk pembaca layar.
    pub visibility_name: Option<String>,
    pub member_title: Option<String>,
    pub is_static: bool,
    pub is_abstract: bool,
}

/// Ringkasan kontrak di kotak kode yang tertutup: `(id: OrderId) → Option<Order>`.
fn signature(n: &Node) -> Option<String> {
    let c = n.code.as_ref()?;
    if c.form.as_deref() == Some("field") {
        return c.ty.clone();
    }
    if c.params.is_empty() && c.returns.is_none() {
        return None;
    }
    let params = format!("({})", params(n));
    Some(match &c.returns {
        Some(r) => format!("{params} → {}", r.ty),
        None => params,
    })
}

fn params(n: &Node) -> String {
    let list = n.code.iter().flat_map(|c| &c.params);
    list.map(|p| format!("{}: {}", p.name, p.ty))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Baris di kartu class diagram, notasi UML: `save(order: &Order): Result<()>`.
fn member_line(n: &Node) -> String {
    let name = n.name.strip_suffix("()").unwrap_or(&n.name);
    let Some(c) = &n.code else { return name.to_string() };
    if c.form.as_deref() == Some("field") {
        return match &c.ty {
            Some(ty) => format!("{name}: {ty}"),
            None => name.to_string(),
        };
    }
    let returns = c.returns.as_ref().map(|r| format!(": {}", r.ty)).unwrap_or_default();
    format!("{name}({}){returns}", params(n))
}

fn visibility(n: &Node) -> Option<&'static str> {
    match n.code.as_ref()?.visibility.as_deref()? {
        "public" => Some("+"),
        "private" => Some("−"),
        "protected" => Some("#"),
        "internal" => Some("~"),
        _ => None,
    }
}

fn member_title(n: &Node, text: &str) -> String {
    let mut parts = vec![text.to_owned()];
    if let Some(code) = &n.code {
        let flags = [
            ("async", code.is_async),
            ("static", code.is_static),
            ("abstract", code.is_abstract),
        ]
        .into_iter()
        .filter_map(|(name, active)| active.then_some(name))
        .collect::<Vec<_>>();
        if !flags.is_empty() {
            parts.push(flags.join(", "));
        }
        if !code.throws.is_empty() {
            let types = code.throws.iter().map(|t| t.ty.as_str()).collect::<Vec<_>>();
            parts.push(format!("throws {}", types.join(", ")));
        }
    }
    parts.extend(n.description.iter().filter(|s| !s.is_empty()).cloned());
    parts.join("\n")
}

fn scene_box(tree: &Tree, rect: MapBox, lang: Lang) -> Option<SceneBox> {
    let n = tree.node(&rect.id)?;
    let code = n.code.as_ref();
    let form = code.and_then(|c| c.form.as_deref());
    let kind_label = text::kind_name(n.kind, form, n.external, lang);
    let (kind, text, detail) = if rect.member.is_some() {
        (BoxKind::Member, member_line(n), None)
    } else if rect.card {
        // Parameter konstruktor ditulis seperti signature, di bawah nama tipe.
        let ctor = code
            .is_some_and(|c| !c.params.is_empty())
            .then(|| signature(n))
            .flatten();
        (BoxKind::Card, n.name.clone(), ctor)
    } else if rect.region {
        (BoxKind::Region, n.name.clone(), None)
    } else {
        let opens = tree.has_children(&rect.id);
        (
            BoxKind::Place { opens },
            n.name.clone(),
            n.tech.clone().or_else(|| signature(n)),
        )
    };
    Some(SceneBox {
        rect,
        kind,
        member_title: (kind == BoxKind::Member).then(|| member_title(n, &text)),
        text,
        kind_label,
        description: n.description.clone().filter(|d| !d.is_empty()),
        detail,
        visibility: visibility(n),
        visibility_name: code.and_then(|c| c.visibility.clone()),
        is_static: code.is_some_and(|c| c.is_static),
        is_abstract: code.is_some_and(|c| c.is_abstract),
    })
}

/// Peta menggambar wilayah dan kartu dahulu, lalu tempat dan baris kartu.
pub fn scene_boxes(tree: &Tree, boxes: Vec<MapBox>, lang: Lang) -> Vec<SceneBox> {
    let mut boxes: Vec<SceneBox> = boxes.into_iter().filter_map(|b| scene_box(tree, b, lang)).collect();
    boxes.sort_by_key(|b| (!matches!(b.kind, BoxKind::Region | BoxKind::Card), b.rect.depth));
    boxes
}
