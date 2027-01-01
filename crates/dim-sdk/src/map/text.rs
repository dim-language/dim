//! Semua teks peta untuk pengguna, dalam bahasa Indonesia dan Inggris. Docs, editor, dan viewer web
//! mengambil teks dari sini supaya tidak ada yang menulis versinya sendiri.

use std::collections::HashMap;

use crate::i18n::Lang;
use crate::map::tree::{LiftedEdge, Tree};
use crate::model::Kind;
use crate::model::{Dir, Element, Op, Protocol, Relation, TypeRef};

/// Nama jenis elemen dari keyword-nya: "Sistem", "External System", "class", ...
pub fn kind_name(keyword: &str, external: bool, lang: Lang) -> String {
    let name = match (keyword, lang) {
        ("person", Lang::Id) => "Orang",
        ("system", Lang::Id) => "Sistem",
        ("component", Lang::Id) => "Komponen",
        ("person", _) => "Person",
        ("system", _) => "System",
        ("container", _) => "Container",
        ("component", _) => "Component",
        ("endpoint", _) => "Endpoint",
        ("environment", Lang::Id) => "Lingkungan",
        ("environment", _) => "Environment",
        ("node", _) => "Node",
        ("infra", _) => "Infra",
        ("deploy", _) => "Deploy",
        (other, _) => other,
    };
    match (external, lang) {
        (true, Lang::Id) => format!("{name} eksternal"),
        (true, Lang::En) => format!("External {name}"),
        (false, _) => name.to_string(),
    }
}

/// Golongan anak untuk [`child_summary`]: semua unit kode dihitung bersama.
fn group(keyword: &str) -> &str {
    match Kind::from_keyword(keyword) {
        Some(k) if k.is_code() => "code",
        _ => keyword,
    }
}

/// Isi satu elemen per jenis: "1 komponen, 1 kode" / "1 component, 1 code element".
pub fn child_summary(tree: &Tree, id: &str, lang: Lang) -> String {
    let mut counts = HashMap::new();
    for child in tree.children(Some(id)).iter().filter_map(|id| tree.node(id)) {
        *counts.entry(group(child.keyword())).or_insert(0usize) += 1;
    }
    let members = tree.members(id);
    let variants = members.first().is_some_and(|m| m.variant);
    let members = members.len();
    ["person", "system", "container", "component", "endpoint", "code"]
        .into_iter()
        .filter_map(|kind| {
            let &count = counts.get(kind)?;
            let label = match (kind, lang, count) {
                ("person", Lang::Id, _) => "orang",
                ("system", Lang::Id, _) => "sistem",
                ("component", Lang::Id, _) => "komponen",
                ("container", Lang::Id, _) => "container",
                ("endpoint", Lang::Id, _) => "endpoint",
                (_, Lang::Id, _) => "kode",
                ("person", _, 1) => "person",
                ("person", _, _) => "people",
                ("system", _, 1) => "system",
                ("system", _, _) => "systems",
                ("container", _, 1) => "container",
                ("container", _, _) => "containers",
                ("component", _, 1) => "component",
                ("component", _, _) => "components",
                ("endpoint", _, 1) => "endpoint",
                ("endpoint", _, _) => "endpoints",
                (_, _, 1) => "code element",
                _ => "code elements",
            };
            Some(format!("{count} {label}"))
        })
        .chain((members > 0).then(|| match (lang, variants, members) {
            (Lang::Id, false, n) => format!("{n} field"),
            (Lang::Id, true, n) => format!("{n} varian"),
            (Lang::En, false, 1) => "1 field".to_string(),
            (Lang::En, false, n) => format!("{n} fields"),
            (Lang::En, true, 1) => "1 variant".to_string(),
            (Lang::En, true, n) => format!("{n} variants"),
        }))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Ekspresi tipe untuk dibaca: tipe bernama memakai nama elemennya, mis. `Order[]`, `map<uuid, Price>`.
pub fn type_text(tree: &Tree, ty: &TypeRef) -> String {
    match ty {
        TypeRef::Primitive(p) => p.as_str().to_string(),
        TypeRef::Ref(path) => tree.node(path).map_or_else(
            || path.rsplit('.').next().unwrap_or(path).to_string(),
            |e| e.name().to_string(),
        ),
        TypeRef::List(t) => format!("{}[]", type_text(tree, t)),
        TypeRef::Optional(t) => format!("{}?", type_text(tree, t)),
        TypeRef::Map(m) => format!("map<{}, {}>", type_text(tree, &m.key), type_text(tree, &m.value)),
    }
}

/// Nama teknologi dari `dim.config`, dipisah koma.
pub fn techs(tree: &Tree, ids: &[String]) -> String {
    ids.iter()
        .map(|id| {
            tree.model
                .config
                .techs
                .iter()
                .find(|t| &t.id == id)
                .map_or(id.as_str(), |t| t.name.as_str())
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Kontrak endpoint dalam satu baris: `POST /orders`, `OrderService/Create`, `query order`, `event orderPaid`.
pub fn endpoint_line(protocol: &Protocol) -> String {
    match protocol {
        Protocol::Http(h) => format!("{} {}", h.method.as_str().to_ascii_uppercase(), h.full_path),
        Protocol::Grpc(g) => format!("{}/{}", g.service, g.rpc),
        Protocol::Graphql(g) => format!("{} {}", g.operation.as_str(), g.field),
        Protocol::Event(e) => format!("event {}", e.event),
    }
}

/// Keterangan singkat di bawah nama elemen tertutup: teknologi, kontrak endpoint, atau signature.
pub fn detail(tree: &Tree, e: &Element) -> Option<String> {
    let text = match e {
        Element::Endpoint(ep) => endpoint_line(&ep.protocol),
        Element::Code(_) => return crate::map::scene::signature(tree, e),
        _ => techs(tree, e.techs()),
    };
    (!text.is_empty()).then_some(text)
}

/// Kata kerja `op` dalam bahasa tampilan.
pub fn op_word(op: Op, lang: Lang) -> &'static str {
    match lang {
        Lang::En => op.as_str(),
        Lang::Id => match op {
            Op::Use => "pakai",
            Op::Call => "panggil",
            Op::Read => "baca",
            Op::Write => "tulis",
            Op::Publish => "terbitkan",
            Op::Subscribe => "langganan",
            Op::Inherits => "mewarisi",
            Op::Implements => "mengimplementasi",
            Op::Owns => "memiliki",
            Op::Refers => "merujuk",
        },
    }
}

/// Label relasi (SPEC §9.6): yang ditulis, atau yang diturunkan dari strukturnya.
pub fn relation_label(tree: &Tree, r: &Relation, lang: Lang) -> Option<String> {
    if let Some(label) = &r.label {
        return Some(label.clone());
    }
    if let Some(Element::Endpoint(ep)) = tree.node(&r.to) {
        match (&ep.protocol, r.op) {
            (Protocol::Event(e), Op::Publish | Op::Subscribe) => return Some(e.event.clone()),
            (Protocol::Event(_), _) => {}
            (p, Op::Call) => return Some(endpoint_line(p)),
            _ => {}
        }
    }
    if r.op.is_structural() {
        return Some(op_word(r.op, lang).to_string());
    }
    if matches!(r.op, Op::Read | Op::Write | Op::Publish | Op::Subscribe) && !r.data.is_empty() {
        let mut types: Vec<String> = Vec::new();
        for d in &r.data {
            let t = type_text(tree, &d.ty);
            if !types.contains(&t) {
                types.push(t);
            }
        }
        return Some(format!("{} {}", op_word(r.op, lang), types.join(", ")));
    }
    None
}

/// Label langkah: catatan step, label relasinya, atau `op`-nya.
pub fn step_label(tree: &Tree, note: Option<&str>, relation: &str, lang: Lang) -> String {
    if let Some(note) = note {
        return note.to_string();
    }
    let Some(r) = tree.relation(relation) else {
        return String::new();
    };
    relation_label(tree, r, lang).unwrap_or_else(|| op_word(r.op, lang).to_string())
}

/// Data yang dikirim dan diambil lewat panah: "kirim Order · ambil Receipt".
pub fn data_text(tree: &Tree, e: &LiftedEdge, lang: Lang) -> String {
    let part = |dir: Dir, verb: &str| {
        let d = e.data.iter().find(|d| d.dir == dir)?;
        let what = d
            .types
            .iter()
            .map(|t| type_text(tree, t))
            .collect::<Vec<_>>()
            .join(", ");
        Some(format!("{verb} {what}"))
    };
    [
        part(Dir::Push, lang.pick("kirim", "send")),
        part(Dir::Pull, lang.pick("ambil", "receive")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ")
}

/// Keterangan satu panah di daftar relasi: rekursif, operasi, data, dan jumlah relasi yang digabung.
pub fn route_meta(tree: &Tree, e: &LiftedEdge, lang: Lang) -> String {
    let recursive = (e.from == e.to).then(|| lang.pick("rekursif", "recursive").to_string());
    let relations = (e.sources.len() > 1).then(|| relations(e.sources.len(), lang));
    let ops = e.ops.iter().map(|op| op.as_str()).collect::<Vec<_>>().join(", ");
    [
        recursive,
        route_label(tree, e, lang),
        Some(ops),
        Some(data_text(tree, e, lang)),
        relations,
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ")
}

/// Label panah: label relasinya kalau panah itu satu relasi yang tidak di-lift (SPEC §14.3).
pub fn route_label(tree: &Tree, e: &LiftedEdge, lang: Lang) -> Option<String> {
    let [only] = e.sources.as_slice() else { return None };
    let r = tree.relation(only)?;
    (r.from == e.from && r.to == e.to)
        .then(|| relation_label(tree, r, lang))
        .flatten()
}

pub fn relations(n: usize, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("{n} relasi"),
        Lang::En if n == 1 => "1 relation".to_string(),
        Lang::En => format!("{n} relations"),
    }
}

/// Panjang alur: "7 langkah" / "7 steps".
pub fn steps(n: usize, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("{n} langkah"),
        Lang::En if n == 1 => "1 step".to_string(),
        Lang::En => format!("{n} steps"),
    }
}

/// Judul panel langkah: "Langkah Checkout" / "Checkout steps".
pub fn flow_title(name: &str, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("Langkah {name}"),
        Lang::En => format!("{name} steps"),
    }
}

/// Nomor langkah di alur aslinya, kalau nomor di peta berbeda karena ada langkah yang tidak tampil.
pub fn original_step(n: &str, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("Langkah asal {n}"),
        Lang::En => format!("Original step {n}"),
    }
}

/// Beberapa langkah berurutan yang jatuh ke panah yang sama.
pub fn merged_steps(first: &str, last: &str, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("Langkah {first}–{last} digabung"),
        Lang::En => format!("Steps {first}–{last} merged"),
    }
}

/// Rentang langkah alur yang menyentuh satu elemen: "langkah 2–5" / "steps 2–5".
pub fn step_range(first: &str, last: &str, lang: Lang) -> String {
    match (first == last, lang) {
        (true, Lang::Id) => format!("langkah {first}"),
        (false, Lang::Id) => format!("langkah {first}–{last}"),
        (true, Lang::En) => format!("step {first}"),
        (false, Lang::En) => format!("steps {first}–{last}"),
    }
}

/// Catatan untuk langkah yang relasinya ada di dalam satu elemen pada level ini.
pub fn hidden_steps(n: usize, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("{n} langkah tidak tampil karena relasinya berada di dalam satu elemen di level ini."),
        Lang::En if n == 1 => {
            "1 step is hidden because its relation is inside a single element at this level.".to_string()
        }
        Lang::En => {
            format!("{n} steps are hidden because their relations are inside individual elements at this level.")
        }
    }
}

/// Belum ada panah antar elemen yang terlihat pada zoom ini.
pub fn no_routes(lang: Lang) -> &'static str {
    lang.pick(
        "Belum ada panah antar elemen yang terlihat. Perbesar peta untuk melihat relasi di dalamnya.",
        "No arrows connect visible elements yet. Zoom in to see the relations inside them.",
    )
}

/// Judul cabang di daftar langkah: "alt · Pembayaran berhasil" untuk `alt`, "opsional · …" untuk `opt`,
/// "paralel · …" untuk `par`.
pub fn branch_title(block: &str, label: &str, lang: Lang) -> String {
    let word = match (block, lang) {
        ("opt", Lang::Id) => "opsional",
        ("opt", Lang::En) => "optional",
        ("par", Lang::Id) => "paralel",
        ("par", Lang::En) => "parallel",
        (_, Lang::Id) => "pilihan",
        (_, Lang::En) => "alternative",
    };
    format!("{word} · {label}")
}

/// Relasi dengan kedua ujung di dalam satu elemen.
pub fn inside(name: &str, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("Di dalam {name}"),
        Lang::En => format!("Inside {name}"),
    }
}

/// Kata di antara dua ujung panah untuk pembaca layar: "Web App ke API".
pub fn to(lang: Lang) -> &'static str {
    lang.pick("ke", "to")
}

/// Label tombol pada kotak: "Perbesar API".
pub fn zoom_to(name: &str, lang: Lang) -> String {
    format!("{} {name}", lang.pick("Perbesar", "Zoom to"))
}
