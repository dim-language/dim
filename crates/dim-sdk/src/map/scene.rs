//! Kotak peta beserta teksnya: nama, jenis, teknologi atau signature, tampilan dari `style`, dan baris kartu
//! class diagram. Isi peta lengkap untuk satu keadaan disusun di [`crate::map::view()`].

use serde::Serialize;

use crate::i18n::Lang;
use crate::map::layout::MapBox;
use crate::map::style::{Appearance, appearance};
use crate::map::text::{self, type_text};
use crate::map::tree::{Member, Tree};
use crate::model::{CodeForm, Element, Param, Returns, Throws, Visibility};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum BoxKind {
    /// Elemen tertutup. `opens`: punya isi, jadi bisa dibuka.
    Place { opens: bool },
    /// Elemen terbuka yang membungkus anaknya.
    Region,
    /// Tipe terbuka, digambar sebagai kartu class diagram.
    Card,
    /// Baris field, varian, atau method di dalam kartu.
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
    /// Ikon dan latar dari `style` di `dim.config`.
    #[serde(flatten)]
    pub appearance: Appearance,
    /// Elemen eksternal, digambar dengan garis putus-putus.
    pub external: bool,
    /// Deskripsi elemen, untuk tooltip.
    pub description: Option<String>,
    /// Teknologi, kontrak endpoint, atau signature.
    pub detail: Option<String>,
    /// Simbol visibilitas UML untuk baris kartu (`+`, `−`, `#`, `~`).
    pub visibility: Option<&'static str>,
    /// Visibilitas yang ditulis (`public`, `private`, ...), untuk pembaca layar.
    pub visibility_name: Option<String>,
    pub member_title: Option<String>,
    pub is_static: bool,
    pub is_abstract: bool,
}

/// Parameter, hasil, dan error elemen kode yang punya signature.
struct Sig<'a> {
    params: &'a [Param],
    returns: Option<&'a Returns>,
    throws: &'a [Throws],
}

fn sig(e: &Element) -> Option<Sig<'_>> {
    let Element::Code(c) = e else { return None };
    match &c.form {
        CodeForm::Function(f) => Some(Sig {
            params: &f.params,
            returns: f.returns.as_ref(),
            throws: &f.throws,
        }),
        CodeForm::Method(m) => Some(Sig {
            params: &m.params,
            returns: m.returns.as_ref(),
            throws: &m.throws,
        }),
        CodeForm::Constructor(k) => Some(Sig {
            params: &k.params,
            returns: None,
            throws: &k.throws,
        }),
        _ => None,
    }
}

fn params(tree: &Tree, s: &Sig) -> String {
    s.params
        .iter()
        .map(|p| format!("{}: {}", p.id, type_text(tree, &p.ty)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Ringkasan kontrak di kotak kode yang tertutup: `(id: OrderId) → Order?`; untuk alias, tipenya.
pub fn signature(tree: &Tree, e: &Element) -> Option<String> {
    if let Element::Code(c) = e
        && let CodeForm::Alias(a) = &c.form
    {
        return Some(type_text(tree, &a.ty));
    }
    let s = sig(e)?;
    let params = format!("({})", params(tree, &s));
    Some(match s.returns {
        Some(r) => format!("{params} → {}", type_text(tree, &r.ty)),
        None => params,
    })
}

/// Baris elemen di kartu class diagram, notasi UML: `save(order: Order): Order`.
fn member_line(tree: &Tree, e: &Element) -> String {
    let Some(s) = sig(e) else { return e.name().to_string() };
    // Nama seperti `charge()` sudah menandai fungsi; kurungnya diganti parameter.
    let name = e.name().strip_suffix("()").unwrap_or(e.name());
    let returns = s
        .returns
        .map(|r| format!(": {}", type_text(tree, &r.ty)))
        .unwrap_or_default();
    format!("{name}({}){returns}", params(tree, &s))
}

/// Baris field atau varian: `total: decimal`, `paid`, `card(CardPayment)`.
fn field_line(tree: &Tree, m: &Member) -> String {
    match (m.ty, m.variant) {
        (Some(ty), false) => format!("{}: {}", m.name, type_text(tree, ty)),
        (Some(ty), true) => format!("{}({})", m.name, type_text(tree, ty)),
        (None, _) => m.name.to_string(),
    }
}

fn visibility_of(e: &Element) -> Option<Visibility> {
    let Element::Code(c) = e else { return None };
    match &c.form {
        CodeForm::Class(x) => x.visibility,
        CodeForm::Interface(x) => x.visibility,
        CodeForm::Method(x) => x.visibility,
        CodeForm::Constructor(x) => x.visibility,
        _ => None,
    }
}

fn symbol(v: Visibility) -> Option<&'static str> {
    match v.as_str() {
        "public" => Some("+"),
        "private" => Some("−"),
        "protected" => Some("#"),
        "internal" => Some("~"),
        _ => None,
    }
}

/// Penanda `async`, `static`, `abstract`.
fn flags(e: &Element) -> (bool, bool, bool) {
    let Element::Code(c) = e else {
        return (false, false, false);
    };
    match &c.form {
        CodeForm::Function(f) => (f.is_async, false, false),
        CodeForm::Method(m) => (m.is_async, m.is_static, m.is_abstract),
        CodeForm::Class(k) => (false, false, k.is_abstract),
        _ => (false, false, false),
    }
}

fn member_title(tree: &Tree, e: &Element, text: &str) -> String {
    let mut parts = vec![text.to_owned()];
    let (is_async, is_static, is_abstract) = flags(e);
    let flags = [("async", is_async), ("static", is_static), ("abstract", is_abstract)]
        .into_iter()
        .filter_map(|(name, active)| active.then_some(name))
        .collect::<Vec<_>>();
    if !flags.is_empty() {
        parts.push(flags.join(", "));
    }
    if let Some(s) = sig(e)
        && !s.throws.is_empty()
    {
        let types = s.throws.iter().map(|t| type_text(tree, &t.ty)).collect::<Vec<_>>();
        parts.push(format!("throws {}", types.join(", ")));
    }
    parts.extend(e.base().description.iter().filter(|s| !s.is_empty()).cloned());
    parts.join("\n")
}

fn field_box(tree: &Tree, rect: MapBox, lang: Lang) -> Option<SceneBox> {
    let card = rect.member.clone()?;
    let name = rect.field.as_deref()?;
    let members = tree.members(&card);
    let m = *members.iter().find(|m| m.name == name)?;
    let text = field_line(tree, &m);
    let kind = if m.variant { "variant" } else { "field" };
    let mut title = vec![text.clone()];
    title.extend(m.description.map(str::to_string));
    Some(SceneBox {
        rect,
        kind: BoxKind::Member,
        member_title: Some(title.join("\n")),
        text,
        kind_label: text::kind_name(kind, false, lang),
        appearance: Appearance::default(),
        external: tree.external(&card),
        description: m.description.map(str::to_string),
        detail: None,
        visibility: None,
        visibility_name: None,
        is_static: false,
        is_abstract: false,
    })
}

fn scene_box(tree: &Tree, rect: MapBox, lang: Lang) -> Option<SceneBox> {
    if rect.field.is_some() {
        return field_box(tree, rect, lang);
    }
    let n = tree.node(&rect.id)?;
    let external = tree.external(&rect.id);
    let kind_label = text::kind_name(n.keyword(), external, lang);
    let (kind, text, detail) = if rect.member.is_some() {
        (BoxKind::Member, member_line(tree, n), None)
    } else if rect.card {
        (BoxKind::Card, n.name().to_string(), None)
    } else if rect.region {
        (BoxKind::Region, n.name().to_string(), None)
    } else {
        let opens = tree.opens(&rect.id);
        (BoxKind::Place { opens }, n.name().to_string(), text::detail(tree, n))
    };
    let visibility = visibility_of(n);
    let (_, is_static, is_abstract) = flags(n);
    Some(SceneBox {
        rect,
        kind,
        member_title: (kind == BoxKind::Member).then(|| member_title(tree, n, &text)),
        text,
        kind_label,
        appearance: appearance(tree.model, n),
        external,
        description: n.base().description.clone().filter(|d| !d.is_empty()),
        detail,
        visibility: visibility.and_then(symbol),
        visibility_name: visibility.map(|v| v.as_str().to_string()),
        is_static,
        is_abstract,
    })
}

/// Peta menggambar wilayah dan kartu dahulu, lalu tempat dan baris kartu.
pub fn scene_boxes(tree: &Tree, boxes: Vec<MapBox>, lang: Lang) -> Vec<SceneBox> {
    let mut boxes: Vec<SceneBox> = boxes.into_iter().filter_map(|b| scene_box(tree, b, lang)).collect();
    boxes.sort_by_key(|b| (!matches!(b.kind, BoxKind::Region | BoxKind::Card), b.rect.depth));
    boxes
}
