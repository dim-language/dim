//! Semua teks peta untuk pengguna, dalam bahasa Indonesia dan Inggris. Docs, editor, dan viewer web
//! mengambil teks dari sini supaya tidak ada yang menulis versinya sendiri.

use std::collections::HashMap;

use crate::i18n::Lang;
use crate::map::tree::{LiftedEdge, Tree};
use crate::model::Dir;
use crate::vocab;

/// Nama jenis elemen: "Sistem", "External System", "class", ...
pub fn kind_name(kind: &str, form: Option<&str>, external: bool, lang: Lang) -> String {
    let name = match (kind, lang) {
        ("person", Lang::Id) => "Orang",
        ("system", Lang::Id) => "Sistem",
        ("component", Lang::Id) => "Komponen",
        ("person", _) => "Person",
        ("system", _) => "System",
        ("container", _) => "Container",
        ("component", _) => "Component",
        (_, Lang::Id) => form.unwrap_or("Kode"),
        _ => form.unwrap_or("Code"),
    };
    match (external, lang) {
        (true, Lang::Id) => format!("{name} eksternal"),
        (true, Lang::En) => format!("External {name}"),
        (false, _) => name.to_string(),
    }
}

/// Isi satu elemen per jenis: "1 komponen, 1 kode" / "1 component, 1 code element".
pub fn child_summary(tree: &Tree, id: &str, lang: Lang) -> String {
    let mut counts = HashMap::new();
    for child in tree.children(Some(id)).iter().filter_map(|id| tree.node(id)) {
        *counts.entry(child.kind).or_insert(0usize) += 1;
    }
    vocab::KINDS
        .iter()
        .filter_map(|kind| {
            let kind = kind.as_str();
            let &count = counts.get(kind)?;
            let label = match (kind, lang, count) {
                ("person", Lang::Id, _) => "orang",
                ("system", Lang::Id, _) => "sistem",
                ("component", Lang::Id, _) => "komponen",
                ("container", Lang::Id, _) => "container",
                (_, Lang::Id, _) => "kode",
                ("person", _, 1) => "person",
                ("person", _, _) => "people",
                ("system", _, 1) => "system",
                ("system", _, _) => "systems",
                ("container", _, 1) => "container",
                ("container", _, _) => "containers",
                ("component", _, 1) => "component",
                ("component", _, _) => "components",
                (_, _, 1) => "code element",
                _ => "code elements",
            };
            Some(format!("{count} {label}"))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Data yang dikirim dan diambil lewat panah: "kirim Order · ambil Receipt".
pub fn data_text(e: &LiftedEdge, lang: Lang) -> String {
    let part = |dir: Dir, verb: &str| {
        let d = e.data.iter().find(|d| d.dir == dir)?;
        let what = if d.payload.is_empty() {
            "data".to_string()
        } else {
            d.payload.join(", ")
        };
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
pub fn route_meta(e: &LiftedEdge, lang: Lang) -> String {
    let recursive = (e.from == e.to).then(|| lang.pick("rekursif", "recursive").to_string());
    let relations = (e.sources.len() > 1).then(|| relations(e.sources.len(), lang));
    [recursive, Some(e.ops.join(", ")), Some(data_text(e, lang)), relations]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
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
pub fn original_step(n: usize, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("Langkah asal {n}"),
        Lang::En => format!("Original step {n}"),
    }
}

/// Beberapa langkah berurutan yang jatuh ke panah yang sama.
pub fn merged_steps(first: usize, last: usize, lang: Lang) -> String {
    match lang {
        Lang::Id => format!("Langkah {first}–{last} digabung"),
        Lang::En => format!("Steps {first}–{last} merged"),
    }
}

/// Rentang langkah alur yang menyentuh satu elemen: "langkah 2–5" / "steps 2–5".
pub fn step_range(first: usize, last: usize, lang: Lang) -> String {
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
