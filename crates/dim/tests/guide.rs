//! Contoh di halaman Panduan, Konsep, dan Tutorial docs (id dan en). Spesifikasi diuji di `spec.rs`; di sini setiap
//! blok ```dim yang bukan template harus lolos parser 0.6, supaya contoh yang usang ketahuan saat sintaks berubah.

mod common;

use std::path::{Path, PathBuf};

use common::docs;
use dim::format::format;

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

/// Blok ```dim di satu halaman, dengan nomor baris pembukanya. Blok ```dim contoh-tutorial="…" diisi saat build
/// dari `src/examples`, jadi tidak ikut.
fn blocks(text: &str) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    let mut cur: Option<(usize, String)> = None;
    for (i, line) in text.lines().enumerate() {
        match (&mut cur, line.trim()) {
            (None, "```dim") => cur = Some((i + 1, String::new())),
            (Some(_), "```") => out.push(cur.take().unwrap()),
            (Some((_, b)), _) => {
                b.push_str(line);
                b.push('\n');
            }
            _ => {}
        }
    }
    out
}

/// Template sintaks seperti `<kind> <id> "<nama>"` atau isi yang disingkat `{ … }`.
fn is_template(block: &str) -> bool {
    block.contains('…') || block.contains("...") || block.contains(" <") || block.starts_with('<')
}

#[test]
fn every_guide_block_parses_and_formats_stably() {
    let root = docs().join("src/content/docs");
    let mut files = Vec::new();
    pages(&root, &mut files);
    files.sort();

    let (mut checked, mut templates, mut failures) = (0, 0, Vec::new());
    for file in &files {
        let page = file.strip_prefix(&root).unwrap().display().to_string();
        for (line, block) in blocks(&std::fs::read_to_string(file).unwrap()) {
            if is_template(&block) {
                templates += 1;
                continue;
            }
            checked += 1;
            match format(&block) {
                Ok(once) => {
                    if format(&once).ok().as_ref() != Some(&once) {
                        failures.push(format!("{page}:{line}: hasil format tidak stabil"));
                    }
                }
                Err(diags) => {
                    let first = diags.first().map(|d| d.message.clone()).unwrap_or_default();
                    failures.push(format!("{page}:{line}: {first}\n{block}"));
                }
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
        checked >= 60,
        "hanya {checked} blok yang diperiksa ({templates} template)"
    );
}
