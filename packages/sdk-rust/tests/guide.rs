//! Contoh di halaman Panduan, Konsep, dan Tutorial docs (id dan en). Spesifikasi diuji di `spec.rs`.
//!
//! Setiap blok ```dim yang bukan template diperiksa compiler 0.6, bukan cuma parser:
//!
//! - **File**: blok yang diawali `dim "0.6";` (boleh didahului komentar `// main.dim`). Pembaca disuruh menyimpan
//!   dan menjalankannya, jadi harus lolos `dim check` tanpa satu pesan pun. `dim.config`-nya blok `// dim.config`
//!   di halaman yang sama, atau milik contoh shop. File lain yang di-import diambil dari blok bernama di halaman itu,
//!   lalu dari contoh shop. `verification.dim` memakai proyek contoh lean.
//! - **Potongan**: blok lain, yang memperlihatkan sebagian model. Diperiksa dengan `dim "0.6";` di depannya, dan
//!   hanya boleh gagal karena konteksnya tidak ikut ([`CONTEXT`]).
//!
//! Klaim di bagian "Cek hasilnya" ("ubah ini, pesannya E…") juga dijalankan ([`CLAIMS`]).

mod common;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use common::docs;
use dim::format::format;
use dim::load::MemLoader;
use dim::{Output, compile_with};

/// Error yang wajar untuk potongan: path, extend, step, atau file yang ditulis di bagian lain model, dan elemen atau
/// properti yang diperlihatkan tanpa induknya.
const CONTEXT: [&str; 5] = ["E208", "E609", "E610", "E201", "E001"];

/// Semua halaman `.md` dan `.mdx` di bawah `dir`, kecuali spesifikasi.
fn pages(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path
            .file_name()
            .is_some_and(|n| n == "spesifikasi" || n == "spesifikasi.md")
        {
            continue;
        }
        if path.is_dir() {
            pages(&path, out);
        } else if path.extension().is_some_and(|e| e == "md" || e == "mdx") {
            out.push(path);
        }
    }
}

struct Block {
    /// Nomor baris pembuka blok.
    line: usize,
    text: String,
}

impl Block {
    /// Nama file dari komentar pertama, mis. `// main.dim` atau `// dim.config`.
    fn name(&self) -> Option<&str> {
        let first = self.text.lines().next()?.strip_prefix("// ")?.trim();
        (first.ends_with(".dim") || first == "dim.config").then_some(first)
    }

    /// Blok yang berupa file utuh: baris pertama yang bukan komentar adalah deklarasi versi.
    fn is_file(&self) -> bool {
        self.text
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty() && !l.starts_with("//"))
            .is_some_and(|l| l.starts_with("dim \""))
    }

    /// Template sintaks seperti `<kind> <id> "<nama>"` atau isi yang disingkat `{ … }`.
    fn is_template(&self) -> bool {
        let b = &self.text;
        b.contains('…') || b.contains("...") || b.contains(" <") || b.starts_with('<')
    }
}

/// Blok ```dim di satu halaman. Blok ```dim contoh-tutorial="…" diisi saat build dari `src/examples`, jadi tidak ikut.
fn blocks(text: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut cur: Option<Block> = None;
    for (i, line) in text.lines().enumerate() {
        match (&mut cur, line.trim()) {
            (None, "```dim") => {
                cur = Some(Block {
                    line: i + 1,
                    text: String::new(),
                })
            }
            (Some(_), "```") => out.push(cur.take().unwrap()),
            (Some(b), _) => {
                b.text.push_str(line);
                b.text.push('\n');
            }
            _ => {}
        }
    }
    out
}

/// File contoh shop: `dim.config` dan semua `.dim`.
fn shop() -> BTreeMap<String, String> {
    example_files("shop")
}

fn example_files(project: &str) -> BTreeMap<String, String> {
    let dir = docs().join("examples").join(project);
    std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "dim") || p.ends_with("dim.config"))
        .map(|p| {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            (name, std::fs::read_to_string(&p).unwrap())
        })
        .collect()
}

struct Page {
    name: String,
    blocks: Vec<Block>,
}

impl Page {
    fn read(root: &Path, file: &Path) -> Page {
        Page {
            name: file.strip_prefix(root).unwrap().display().to_string(),
            blocks: blocks(&std::fs::read_to_string(file).unwrap()),
        }
    }

    /// File yang bisa dibaca contoh di halaman ini: contoh shop, ditimpa blok bernama di halaman.
    fn files(&self) -> BTreeMap<String, String> {
        let mut files = shop();
        for b in self.blocks.iter().filter(|b| b.is_file() && !b.is_template()) {
            if let Some(name) = b.name() {
                files.insert(name.to_string(), b.text.clone());
            }
        }
        files
    }

    /// Compile `text`, yang diperlakukan seperti `block`.
    fn compile(&self, block: &Block, text: &str) -> Output {
        let files = if block.name() == Some("verification.dim") {
            example_files("lean")
        } else {
            self.files()
        };
        let config = files["dim.config"].clone();
        match (block.is_file(), block.name()) {
            (true, Some("dim.config")) => compile_with(
                "main.dim",
                "dim \"0.6\";\n",
                &MemLoader::new([("dim.config".to_string(), text.to_string())]),
            ),
            (true, name) => {
                let mut files = files;
                let entry = name.unwrap_or("main.dim").to_string();
                files.insert(entry.clone(), text.to_string());
                compile_with(&entry, text, &MemLoader::new(files))
            }
            (false, _) => compile_with(
                "main.dim",
                &format!("dim \"0.6\";\n{text}"),
                &MemLoader::new([("dim.config".to_string(), config)]),
            ),
        }
    }
}

fn all_pages() -> Vec<Page> {
    let root = docs().join("src/content/docs");
    let mut files = Vec::new();
    pages(&root, &mut files);
    files.sort();
    files.iter().map(|f| Page::read(&root, f)).collect()
}

fn codes(out: &Output) -> Vec<&'static str> {
    out.diagnostics.iter().map(|d| d.code).collect()
}

#[test]
fn every_guide_block_compiles_and_formats_stably() {
    let (mut files, mut fragments, mut templates, mut failures) = (0, 0, 0, Vec::new());
    for page in all_pages() {
        for block in &page.blocks {
            if block.is_template() {
                templates += 1;
                continue;
            }
            let at = format!("{}:{}", page.name, block.line);
            match format(&block.text) {
                Ok(once) if format(&once).ok().as_ref() != Some(&once) => {
                    failures.push(format!("{at}: hasil format tidak stabil"))
                }
                Ok(_) => {}
                Err(diags) => {
                    let first = diags.first().map(|d| d.message.clone()).unwrap_or_default();
                    failures.push(format!("{at}: {first}\n{}", block.text));
                    continue;
                }
            }
            let out = page.compile(block, &block.text);
            let bad: Vec<_> = if block.is_file() {
                files += 1;
                out.diagnostics.iter().collect()
            } else {
                fragments += 1;
                out.diagnostics.iter().filter(|d| !CONTEXT.contains(&d.code)).collect()
            };
            if let Some(d) = bad.first() {
                let kind = if block.is_file() { "file" } else { "potongan" };
                failures.push(format!("{at} ({kind}): {} {}\n{}", d.code, d.message, block.text));
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} blok gagal:\n\n{}",
        failures.len(),
        failures.join("\n\n")
    );
    // Penjaga kalau pembaca blok rusak dan diam-diam tidak memeriksa apa pun.
    assert!(
        files >= 20 && fragments >= 40,
        "hanya {files} file dan {fragments} potongan yang diperiksa ({templates} template)"
    );
}

/// Di mana sebuah klaim "ubah ini" dijalankan.
enum At {
    /// Blok pertama di halaman (en dan id) yang memuat teks yang diganti.
    Page(&'static str),
    /// Satu file contoh shop; model yang di-compile mulai dari `main.dim`.
    Shop(&'static str),
}

struct Claim {
    at: At,
    find: &'static str,
    replace: &'static str,
    code: &'static str,
}

/// Klaim di bagian "Cek hasilnya".
const CLAIMS: &[Claim] = &[
    Claim {
        at: At::Page("menulis/elemen.md"),
        find: "{ role database; tech postgres; }\n}",
        replace: "{ tech postgres; }\n}",
        code: "E205",
    },
    Claim {
        at: At::Page("menulis/relasi.md"),
        find: "{ op write; data push orders.order; }",
        replace: "{ op read; data push orders.order; }",
        code: "E406",
    },
    Claim {
        at: At::Page("menulis/relasi.md"),
        find: "orders -> db",
        replace: "orders -> web",
        code: "E405",
    },
    Claim {
        at: At::Shop("shop.dim"),
        find: "role database;\n    tech postgres;",
        replace: "role database;\n    tech postgress;",
        code: "E104",
    },
    Claim {
        at: At::Page("konsep/endpoint.md"),
        find: "http post \"/login\";",
        replace: "http post \"/login/{attempt}\";",
        code: "E503",
    },
    Claim {
        at: At::Shop("shop.dim"),
        find: "op read;\n    data pull api.orders.order;",
        replace: "op read;\n    data push api.orders.order;",
        code: "E406",
    },
    Claim {
        at: At::Shop("main.dim"),
        find: "\n    case declined \"Payment declined\" {\n      step showDeclined;\n    }",
        replace: "",
        code: "E612",
    },
    Claim {
        at: At::Shop("shop.dim"),
        find: "  container db \"Postgres\"",
        replace: "  container cache \"Cache\" { role cache; }\n  container db \"Postgres\"",
        code: "E701",
    },
    Claim {
        at: At::Shop("shop.dim"),
        find: "        description\n          \"An HTTP client for the payment gateway: signs requests and retries on timeouts.\";\n",
        replace: "",
        code: "E205",
    },
];

#[test]
fn check_the_result_claims_hold() {
    let pages = all_pages();
    let mut failures = Vec::new();
    for claim in CLAIMS {
        match claim.at {
            At::Page(name) => {
                for name in [name.to_string(), format!("id/{name}")] {
                    let page = pages.iter().find(|p| p.name == name).unwrap();
                    let Some(block) = page.blocks.iter().find(|b| b.text.contains(claim.find)) else {
                        failures.push(format!("{name}: tidak ada blok yang memuat {:?}", claim.find));
                        continue;
                    };
                    let out = page.compile(block, &block.text.replacen(claim.find, claim.replace, 1));
                    if !codes(&out).contains(&claim.code) {
                        failures.push(format!("{name}:{}: {} → {:?}", block.line, claim.code, codes(&out)));
                    }
                }
            }
            At::Shop(file) => {
                let mut files = shop();
                let text = files.get_mut(file).unwrap();
                assert!(text.contains(claim.find), "{file} tidak memuat {:?}", claim.find);
                *text = text.replacen(claim.find, claim.replace, 1);
                let out = compile_with("main.dim", &files["main.dim"], &MemLoader::new(files.clone()));
                if !codes(&out).contains(&claim.code) {
                    failures.push(format!("shop/{file}: {} → {:?}", claim.code, codes(&out)));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "klaim yang tidak berlaku:\n{}",
        failures.join("\n")
    );
}

/// Cek hasilnya di Komposisi: memindah `remove shop.reports;` ke atas `extend shop` tidak mengubah model to-be.
#[test]
fn moving_remove_above_extend_keeps_the_to_be_model() {
    let files = shop();
    let compile = |to_be: &str| {
        let mut files = files.clone();
        files.insert("to-be.dim".into(), to_be.into());
        let out = compile_with("to-be.dim", to_be, &MemLoader::new(files));
        assert!(out.diagnostics.is_empty(), "{}", out.render_diagnostics());
        out.model.unwrap().to_json(false)
    };
    let to_be = &files["to-be.dim"];
    let remove = "remove shop.reports;\n";
    assert!(to_be.contains(remove) && to_be.contains("extend shop {"));
    let moved = to_be
        .replacen(remove, "", 1)
        .replacen("extend shop {", &format!("{remove}\nextend shop {{"), 1);
    assert_eq!(compile(to_be), compile(&moved));
}
