//! Perubahan pada teks sumber `.dim` yang dibuat app, bukan diketik: bagian-bagian kecil yang dipakai
//! `ops` untuk menambah, mengganti nama, memindah, dan menghapus elemen dan relasi, dan untuk menjaga
//! `import` saat file proyek ditambah, diganti nama, atau dihapus.

use std::ops::Range;

use crate::ast::{Stmt, Value};
use crate::lexer::{Tok, Token, lex};
use crate::load::join_path;
use crate::parser::parse;

/// Offset byte untuk baris dan kolom compiler (mulai dari 1, kolom dihitung per karakter).
pub fn offset_at(text: &str, line: usize, col: usize) -> usize {
    let start = text
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .sum::<usize>()
        .min(text.len());
    let rest = &text[start..];
    let line_len = rest.find('\n').unwrap_or(rest.len());
    start
        + rest[..line_len]
            .char_indices()
            .nth(col.saturating_sub(1))
            .map_or(line_len, |(i, _)| i)
}

/// Id yang valid dari nama tampilan: huruf kecil, angka, dan `_`. "Web App" jadi `web_app`.
pub fn id_from_name(name: &str) -> String {
    let mut id = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.ends_with('_') && !id.is_empty() {
            id.push('_');
        }
    }
    let id = id.trim_end_matches('_');
    match id.chars().next() {
        None => "elemen".to_string(),
        Some(c) if c.is_ascii_digit() => format!("e{id}"),
        Some(_) => id.to_string(),
    }
}

/// `id` kalau belum dipakai di `taken`, selain itu `id_2`, `id_3`, dan seterusnya.
pub fn unique_id(id: &str, taken: &[&str]) -> String {
    if !taken.contains(&id) {
        return id.to_string();
    }
    (2..)
        .map(|n| format!("{id}_{n}"))
        .find(|candidate| !taken.contains(&candidate.as_str()))
        .unwrap_or_else(|| id.to_string())
}

fn quoted(text: &str) -> String {
    format!(
        "\"{}\"",
        text.replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('\n', "\\n")
            .replace('\t', "\\t")
    )
}

/// Teks dengan `statement` ditambahkan di akhir sebagai baris sendiri.
pub fn append_statement(text: &str, statement: &str) -> String {
    let mut out = terminate_last(text);
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(statement);
    out.push('\n');
    out
}

fn terminate_last(text: &str) -> String {
    let mut out = text.to_string();
    let tokens = tokens_in(text, 0..text.len());
    if let Some(last) = tokens
        .last()
        .filter(|t| !matches!(t.tok, Tok::Semi | Tok::RBrace | Tok::LBrace))
    {
        out.insert(last.span.end, ';');
    }
    out
}

/// Elemen baru di tingkat teratas file.
pub fn add_top_level(text: &str, kind: &str, id: &str, name: &str) -> String {
    append_statement(text, &format!("{kind} {id} {};", quoted(name)))
}

/// Elemen baru di dalam elemen yang statement-nya menempati `parent` (rentang byte, sampai `}` atau `;`).
/// Induk tanpa blok (`system a "A";`) diberi blok.
pub fn add_child(text: &str, parent: Range<usize>, kind: &str, id: &str, name: &str) -> Option<String> {
    insert_child(text, parent, &format!("{kind} {id} {};", quoted(name)), "")
}

/// Sisipkan dan format satu statement baru di dalam `parent`.
pub fn insert_child(text: &str, parent: Range<usize>, statement: &str, _statement_indent: &str) -> Option<String> {
    let body = text.get(parent.clone())?.trim_end();
    let end = parent.start + body.len();
    let statement = statement.trim();
    let mut out = String::with_capacity(text.len() + statement.len() + 8);
    let touched;
    if body.ends_with('}') {
        let close = end - 1;
        let before = terminate_last(&text[parent.start..close]);
        out.push_str(&text[..parent.start]);
        out.push_str(before.trim_end_matches([' ', '\t', '\r']));
        if !out.ends_with('\n') {
            out.push('\n');
        }
        let child = out.len()..out.len() + statement.len();
        out.push_str(statement);
        out.push('\n');
        if let Some((_, margin)) = text[parent.start..close].rsplit_once('\n')
            && margin.chars().all(|c| c == ' ' || c == '\t')
        {
            out.push_str(margin);
        }
        touched = if body.contains('\n') {
            child
        } else {
            parent.start..out.len() + 1
        };
        out.push_str(&text[close..]);
    } else {
        let head = body.strip_suffix(';').unwrap_or(body);
        out.push_str(&text[..parent.start + head.len()]);
        out.push_str(" {\n");
        out.push_str(statement);
        out.push_str("\n}");
        touched = parent.start..out.len();
        let end = with_semicolon(text, parent.start..end).end;
        out.push_str(&text[end..]);
    }
    crate::format::format_touched(&out, std::slice::from_ref(&touched)).ok()
}

/// Relasi baru di akhir file. `label` boleh kosong.
pub fn add_relation(text: &str, from: &str, to: &str, label: &str) -> String {
    let label = label.trim();
    let statement = if label.is_empty() {
        format!("{from} -> {to};")
    } else {
        format!("{from} -> {to} {};", quoted(label))
    };
    append_statement(text, &statement)
}

/// Rentang `range` diperluas sampai `;` penutupnya (span elemen tanpa blok berhenti sebelum `;`).
pub fn with_semicolon(text: &str, range: Range<usize>) -> Range<usize> {
    let rest = &text[range.end..];
    let trimmed = rest.trim_start_matches([' ', '\t']);
    match trimmed.starts_with(';') {
        true => range.start..range.end + rest.len() - trimmed.len() + 1,
        false => range,
    }
}

/// Rentang yang dibuang untuk menghapus statement di `range`: ikut `;`-nya, dan seluruh barisnya kalau baris
/// itu tidak berisi apa-apa lagi.
pub fn statement_extent(text: &str, range: Range<usize>) -> Range<usize> {
    let range = with_semicolon(text, range);
    let line_start = text[..range.start].rfind('\n').map_or(0, |n| n + 1);
    let line_end = text[range.end..].find('\n').map_or(text.len(), |n| range.end + n);
    let alone = text[line_start..range.start].trim().is_empty() && text[range.end..line_end].trim().is_empty();
    match alone {
        true => line_start..(line_end + 1).min(text.len()),
        false => range,
    }
}

/// Terapkan `edits` (rentang byte dan penggantinya, tidak saling tumpang) ke `text`. Rentang di `tracked`
/// ikut digeser supaya tetap menunjuk teks yang sama.
pub fn apply(text: &str, mut edits: Vec<(Range<usize>, String)>, tracked: &mut [Range<usize>]) -> String {
    edits.sort_by_key(|(range, _)| std::cmp::Reverse(range.start));
    let mut out = text.to_string();
    for (range, with) in edits {
        let delta = with.len() as isize - range.len() as isize;
        for t in tracked.iter_mut() {
            if t.start >= range.end {
                t.start = (t.start as isize + delta) as usize;
            }
            if t.end >= range.end {
                t.end = (t.end as isize + delta) as usize;
            }
        }
        out.replace_range(range, &with);
    }
    out
}

/// Apply edits and canonicalize the edited statements in syntactically valid text.
pub fn apply_canonical(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(range, _)| range.start);
    let mut delta = 0;
    let touched = edits
        .iter()
        .map(|(range, replacement)| {
            let start = range.start.saturating_add_signed(delta);
            delta += replacement.len() as isize - range.len() as isize;
            start..start + replacement.len()
        })
        .collect::<Vec<_>>();
    let edited = apply(text, edits, &mut []);
    // Project file operations also work on text with unfinished edits.
    crate::format::format_touched(&edited, &touched).unwrap_or(edited)
}

/// Rentang di `ranges` tanpa yang berada di dalam rentang lain.
pub fn outermost(mut ranges: Vec<Range<usize>>) -> Vec<Range<usize>> {
    ranges.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
    let mut out: Vec<Range<usize>> = Vec::new();
    for r in ranges {
        match out.last() {
            Some(last) if r.start < last.end => {}
            _ => out.push(r),
        }
    }
    out
}

/// Satu perubahan yang mengubah `old` jadi `new`: rentang di `old` dan penggantinya.
pub fn difference(old: &str, new: &str) -> (Range<usize>, String) {
    let prefix = common_prefix(old, new);
    let suffix = common_suffix(&old[prefix..], &new[prefix..]);
    (prefix..old.len() - suffix, new[prefix..new.len() - suffix].to_string())
}

/// Disjoint changes, keeping matching lines between edits out of each replacement.
pub fn differences(old: &str, new: &str) -> Vec<(Range<usize>, String)> {
    let a = old.split_inclusive('\n').collect::<Vec<_>>();
    let b = new.split_inclusive('\n').collect::<Vec<_>>();
    let (a_starts, b_starts) = (line_starts(&a, old.len()), line_starts(&b, new.len()));
    let mut edits = Vec::new();
    let (mut a_from, mut b_from) = (0, 0);
    let matched = match_lines(&a, &b);
    for (i, j) in matched
        .into_iter()
        .enumerate()
        .filter_map(|(i, j)| j.map(|j| (i, j)))
        .chain(std::iter::once((a.len(), b.len())))
    {
        if a_from != a_starts[i] || b_from != b_starts[j] {
            let (range, with) = difference(&old[a_from..a_starts[i]], &new[b_from..b_starts[j]]);
            edits.push((a_from + range.start..a_from + range.end, with));
        }
        if i < a.len() {
            a_from = a_starts[i + 1];
            b_from = b_starts[j + 1];
        }
    }
    edits
}

pub fn canonicalize_changes(old: &str, new: &str) -> String {
    apply_canonical(old, differences(old, new))
}

fn line_starts(lines: &[&str], end: usize) -> Vec<usize> {
    lines
        .iter()
        .scan(0, |at, line| {
            let start = *at;
            *at += line.len();
            Some(start)
        })
        .chain(std::iter::once(end))
        .collect()
}

fn common_prefix(a: &str, b: &str) -> usize {
    a.char_indices()
        .zip(b.chars())
        .find(|((_, x), y)| x != y)
        .map_or(a.len().min(b.len()), |((i, _), _)| i)
}

fn common_suffix(a: &str, b: &str) -> usize {
    a.char_indices()
        .rev()
        .zip(b.chars().rev())
        .find(|((_, x), y)| x != y)
        .map_or(a.len().min(b.len()), |((i, x), _)| a.len() - i - x.len_utf8())
}

/// Untuk setiap baris `a`, baris `b` yang sama dengannya menurut diff baris (urutan terpanjang yang sama).
fn match_lines(a: &[&str], b: &[&str]) -> Vec<Option<usize>> {
    let mut out = vec![None; a.len()];
    let prefix = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    let suffix = a[prefix..]
        .iter()
        .rev()
        .zip(b[prefix..].iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    for (i, slot) in out.iter_mut().enumerate().take(prefix) {
        *slot = Some(i);
    }
    for k in 0..suffix {
        out[a.len() - 1 - k] = Some(b.len() - 1 - k);
    }
    // Bagian tengah, biasanya hanya baris yang sedang diedit: tabel LCS biasa.
    let (x, y) = (&a[prefix..a.len() - suffix], &b[prefix..b.len() - suffix]);
    let width = y.len() + 1;
    let mut table = vec![0u32; (x.len() + 1) * width];
    for i in (0..x.len()).rev() {
        for j in (0..y.len()).rev() {
            table[i * width + j] = match x[i] == y[j] {
                true => table[(i + 1) * width + j + 1] + 1,
                false => table[(i + 1) * width + j].max(table[i * width + j + 1]),
            };
        }
    }
    let (mut i, mut j) = (0, 0);
    while i < x.len() && j < y.len() {
        if x[i] == y[j] {
            out[prefix + i] = Some(prefix + j);
            i += 1;
            j += 1;
        } else if table[(i + 1) * width + j] >= table[i * width + j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// `range` di `old` dipetakan ke `new`, kalau baris-baris yang dicakupnya tidak ikut berubah di antara
/// keduanya. Dipakai untuk mengedit lewat peta selagi teks sedang error: posisi di peta menunjuk ke `old`.
pub fn carry(old: &str, new: &str, range: Range<usize>) -> Option<Range<usize>> {
    if old == new {
        return Some(range);
    }
    if old.is_empty() {
        return Some(0..0);
    }
    let a: Vec<&str> = old.split_inclusive('\n').collect();
    let b: Vec<&str> = new.split_inclusive('\n').collect();
    let matched = match_lines(&a, &b);
    let (mut from, mut to) = (line_starts(&a, old.len()), line_starts(&b, new.len()));
    from.pop();
    to.pop();
    // Baris tempat `pos` berada dan kolom byte-nya. Akhir file dihitung sebagai awal baris sesudah yang terakhir.
    let line_of = |pos: usize| match from.binary_search(&pos) {
        Ok(i) => (i, 0),
        Err(i) if pos >= old.len() && old.ends_with('\n') => (i, pos - old.len()),
        Err(i) => (i - 1, pos - from[i - 1]),
    };
    // Posisi di awal baris bisa dibaca sebagai "awal baris ini" atau "sesudah baris sebelumnya"; yang
    // dipilih adalah yang barisnya tidak berubah.
    let map = |pos: usize, at_start: bool| -> Option<usize> {
        let (i, col) = line_of(pos);
        if col > 0 {
            return matched.get(i).copied().flatten().map(|j| to[j] + col);
        }
        let here = matched.get(i).copied().flatten().map(|j| to[j]);
        let after = match i {
            0 => Some(0),
            _ => matched[i - 1].map(|j| to[j] + b[j].len()),
        };
        if at_start { here.or(after) } else { after.or(here) }
    };
    let start = map(range.start, true)?;
    if range.is_empty() {
        return Some(start..start);
    }
    let end = map(range.end, false)?;
    let (first, _) = line_of(range.start);
    let (last, _) = line_of(range.end - 1);
    for i in first..=last {
        let here = matched.get(i).copied().flatten()?;
        if i > first && matched[i - 1] != Some(here - 1) {
            return None;
        }
    }
    (start <= end).then_some(start..end)
}

/// Satu path di teks: rentangnya dan tulisannya tanpa `::`.
#[derive(Debug, Clone, PartialEq)]
pub struct PathAt {
    pub range: Range<usize>,
    pub text: String,
}

/// Path yang dimulai di token `i`. Mengembalikan path-nya dan indeks token sesudahnya.
fn path_at(tokens: &[Token], i: usize) -> Option<(PathAt, usize)> {
    let start = tokens.get(i)?.span.start;
    let mut j = i + usize::from(tokens[i].tok == Tok::ColonColon);
    let mut parts = Vec::new();
    loop {
        let Tok::Ident(name) = &tokens.get(j)?.tok else {
            return None;
        };
        parts.push(name.as_str());
        j += 1;
        if tokens.get(j).map(|t| &t.tok) != Some(&Tok::Dot) {
            break;
        }
        j += 1;
    }
    let end = tokens[j - 1].span.end;
    Some((
        PathAt {
            range: start..end,
            text: parts.join("."),
        },
        j,
    ))
}

/// Token di `range` milik `text`, dengan span dalam posisi byte `text`.
fn tokens_in(text: &str, range: Range<usize>) -> Vec<Token> {
    let mut tokens = lex(0, &text[range.clone()], &mut Vec::new());
    tokens.pop(); // Eof
    for t in &mut tokens {
        t.span.start += range.start;
        t.span.end += range.start;
    }
    tokens
}

/// Bagian-bagian statement relasi `[id:] from -> to ["label"]`.
#[derive(Debug, Clone, PartialEq)]
pub struct RelationParts {
    pub from: PathAt,
    pub to: PathAt,
    pub label: Option<Range<usize>>,
}

pub fn relation_parts(text: &str, statement: Range<usize>) -> Option<RelationParts> {
    let tokens = tokens_in(text, statement);
    let start = match (tokens.first().map(|t| &t.tok), tokens.get(1).map(|t| &t.tok)) {
        (Some(Tok::Ident(_)), Some(Tok::Colon)) => 2,
        _ => 0,
    };
    let (from, next) = path_at(&tokens, start)?;
    if tokens.get(next)?.tok != Tok::Arrow {
        return None;
    }
    let (to, next) = path_at(&tokens, next + 1)?;
    let label = match tokens.get(next) {
        Some(Token { tok: Tok::Str(_), span }) => Some(span.start..span.end),
        _ => None,
    };
    Some(RelationParts { from, to, label })
}

/// Rentang id dan nama (kalau ditulis) di statement elemen `kind id ["nama"]`.
pub fn element_parts(text: &str, statement: Range<usize>) -> Option<(Range<usize>, Option<Range<usize>>)> {
    let tokens = tokens_in(text, statement);
    let id = match tokens.get(1) {
        Some(Token {
            tok: Tok::Ident(_),
            span,
        }) => span.start..span.end,
        _ => return None,
    };
    let name = match tokens.get(2) {
        Some(Token { tok: Tok::Str(_), span }) => Some(span.start..span.end),
        _ => None,
    };
    Some((id, name))
}

/// Perubahan yang mengisi string opsional: ganti `at` kalau sudah ada, selain itu sisipkan setelah `after`.
/// `value` kosong membuang string itu.
pub fn set_string(text: &str, at: Option<Range<usize>>, after: usize, value: &str) -> Option<(Range<usize>, String)> {
    let value = value.trim();
    match (at, value.is_empty()) {
        (Some(at), true) => {
            let start = text[..at.start].trim_end_matches([' ', '\t']).len();
            Some((start..at.end, String::new()))
        }
        (Some(at), false) => Some((at, quoted(value))),
        (None, true) => None,
        (None, false) => Some((after..after, format!(" {}", quoted(value)))),
    }
}

/// Statement `step <id>` di dalam `flow` (rentang `flow`) yang merujuk salah satu `ids`.
pub fn steps_to(text: &str, flow: Range<usize>, ids: &[&str]) -> Vec<Range<usize>> {
    let tokens = tokens_in(text, flow);
    let mut out = Vec::new();
    for (i, pair) in tokens.windows(2).enumerate() {
        let (Tok::Ident(word), Tok::Ident(id)) = (&pair[0].tok, &pair[1].tok) else {
            continue;
        };
        let starts = i == 0 || matches!(tokens[i - 1].tok, Tok::Semi | Tok::LBrace);
        if word != "step" || !starts || !ids.contains(&id.as_str()) {
            continue;
        }
        let end = tokens[i + 1..]
            .iter()
            .take_while(|t| !matches!(t.tok, Tok::Semi | Tok::RBrace))
            .last()
            .map_or(pair[1].span.end, |t| t.span.end);
        out.push(statement_extent(text, pair[0].span.start..end));
    }
    out
}

/// Statement `extend <path> { … }` di `text`: rentang seluruh statement dan path-nya.
pub fn extends(text: &str) -> Vec<(Range<usize>, PathAt)> {
    let tokens = tokens_in(text, 0..text.len());
    let mut out = Vec::new();
    for i in 0..tokens.len() {
        if tokens[i].tok != Tok::Ident("extend".into()) {
            continue;
        }
        if i > 0 && !matches!(tokens[i - 1].tok, Tok::Semi | Tok::LBrace | Tok::RBrace) {
            continue;
        }
        let Some((path, next)) = path_at(&tokens, i + 1) else {
            continue;
        };
        if tokens.get(next).map(|t| &t.tok) != Some(&Tok::LBrace) {
            continue;
        }
        let mut depth = 0;
        let close = tokens[next..].iter().find(|t| {
            match t.tok {
                Tok::LBrace => depth += 1,
                Tok::RBrace => depth -= 1,
                _ => {}
            }
            depth == 0
        });
        if let Some(close) = close {
            out.push((tokens[i].span.start..close.span.end, path));
        }
    }
    out
}

fn statements(text: &str) -> Vec<Stmt> {
    let mut diagnostics = Vec::new();
    let tokens = lex(0, text, &mut diagnostics);
    parse(tokens, &mut diagnostics)
}

fn imports(text: &str) -> Vec<(crate::ast::FileRef, bool)> {
    statements(text)
        .into_iter()
        .filter_map(|stmt| match stmt {
            Stmt::Import(file) => Some((file, false)),
            Stmt::Amends(file) => Some((file, true)),
            _ => None,
        })
        .collect()
}

/// Path dari folder `importer` ke `target`; keduanya relatif terhadap folder file utama.
pub fn relative_path(importer: &str, target: &str) -> String {
    let from: Vec<&str> = importer
        .rsplit_once('/')
        .map_or("", |(directory, _)| directory)
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let to: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let mut parts = vec![".."; from.len() - shared];
    parts.extend(&to[shared..]);
    if parts.is_empty() {
        ".".to_string()
    } else {
        parts.join("/")
    }
}

/// Keep implementation locations pointing to the same paths when this declaration moves files.
pub fn rebase_sources(from: &str, to: &str, source: &str, statement: Range<usize>) -> Vec<(Range<usize>, String)> {
    let mut edits = Vec::new();
    for item in statements(&source[statement.clone()]) {
        gather_sources(&item, statement.start, from, to, &mut edits);
    }
    edits
}

fn gather_sources(stmt: &Stmt, at: usize, from: &str, to: &str, edits: &mut Vec<(Range<usize>, String)>) {
    match stmt {
        Stmt::Element(element) => {
            for child in &element.body {
                gather_sources(child, at, from, to, edits);
            }
        }
        Stmt::Attribute(a) if a.key.name == "source" => {
            let [Value::Str(source)] = a.values.as_slice() else {
                return;
            };
            if source.value.contains("://") {
                return;
            }
            let (path, line) = source.value.split_once(':').unwrap_or((&source.value, ""));
            let rebased = relative_path(to, &join_path(from, path));
            if rebased != path {
                let value = if line.is_empty() {
                    rebased
                } else {
                    format!("{rebased}:{line}")
                };
                edits.push((at + source.span.start..at + source.span.end, quoted(&value)));
            }
        }
        _ => {}
    }
}

/// `text` dengan `import "target";` ditambahkan setelah import terakhir (atau di awal file).
/// `None` kalau file itu sudah di-import.
pub fn add_import(importer: &str, text: &str, target: &str) -> Option<String> {
    let statements = statements(text);
    if statements.iter().any(|stmt| match stmt {
        Stmt::Import(file) | Stmt::Amends(file) => join_path(importer, &file.path.value) == target,
        _ => false,
    }) {
        return None;
    }
    let line = format!("import {};\n", quoted(&relative_path(importer, target)));
    if let Some(last) = statements
        .iter()
        .rfind(|stmt| matches!(stmt, Stmt::Version(_) | Stmt::Amends(_) | Stmt::Import(_)))
    {
        let span = last.span();
        let at = with_semicolon(text, span.start..span.end).end;
        let rest = &text[at..];
        let end_of_line = rest.find('\n').map_or(text.len(), |n| at + n);
        let tail = text[at..end_of_line].trim_start();
        let shares_line = !tail.is_empty() && !tail.starts_with("//");
        if shares_line {
            let split = rest.len() - rest.trim_start_matches([' ', '\t']).len();
            let head = terminate_last(&text[..at]);
            return Some(format!("{head}\n{line}{}", &rest[split..]));
        }
        let end = (end_of_line + 1).min(text.len());
        let mut out = terminate_last(&text[..end]);
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&line);
        out.push_str(&text[end..]);
        return Some(out);
    }
    let at = statements.first().map_or_else(
        || {
            tokens_in(text, 0..text.len())
                .first()
                .map_or(text.len(), |t| t.span.start)
        },
        |stmt| stmt.span().start,
    );
    let line_start = text[..at].rfind('\n').map_or(0, |n| n + 1);
    let at = if text[line_start..at].trim().is_empty() {
        line_start
    } else {
        at
    };
    let mut out = text[..at].to_string();
    if !out.is_empty() && !out.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(&line);
    if !text[at..].trim().is_empty() {
        out.push('\n');
    }
    out.push_str(&text[at..]);
    Some(out)
}

/// `text` dengan semua import ke `old` diarahkan ke `new`. `None` kalau tidak ada yang berubah.
pub fn retarget_imports(importer: &str, text: &str, old: &str, new: &str) -> Option<String> {
    let edits = imports(text)
        .into_iter()
        .filter(|(file, _)| join_path(importer, &file.path.value) == old)
        .map(|(file, _)| {
            (
                file.path.span.start..file.path.span.end,
                quoted(&relative_path(importer, new)),
            )
        })
        .collect::<Vec<_>>();
    (!edits.is_empty()).then(|| apply_canonical(text, edits))
}

/// `text` milik file yang pindah dari `old` ke `new`, dengan path import dihitung ulang dari folder barunya.
/// `None` kalau tidak ada yang berubah.
pub fn rebase_imports(old: &str, new: &str, text: &str) -> Option<String> {
    let edits = imports(text)
        .into_iter()
        .filter_map(|(file, _)| {
            let moved = relative_path(new, &join_path(old, &file.path.value));
            (moved != file.path.value).then(|| (file.path.span.start..file.path.span.end, quoted(&moved)))
        })
        .collect::<Vec<_>>();
    (!edits.is_empty()).then(|| apply_canonical(text, edits))
}

/// `text` tanpa import ke `target`. `None` kalau tidak ada yang berubah.
pub fn drop_imports(importer: &str, text: &str, target: &str) -> Option<String> {
    drop_file_refs(importer, text, target, true)
}

/// Remove imports to the missing file, keeping amends so validation can report a missing base.
pub fn drop_plain_imports(importer: &str, text: &str, target: &str) -> Option<String> {
    drop_file_refs(importer, text, target, false)
}

fn drop_file_refs(importer: &str, text: &str, target: &str, include_amends: bool) -> Option<String> {
    let edits = imports(text)
        .into_iter()
        .filter(|(file, amends)| (include_amends || !amends) && join_path(importer, &file.path.value) == target)
        .map(|(file, _)| (statement_extent(text, file.span.start..file.span.end), String::new()))
        .collect::<Vec<_>>();
    (!edits.is_empty()).then(|| apply_canonical(text, edits))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rentang statement elemen `id`, dari span yang dilaporkan compiler.
    fn span_of(text: &str, id: &str) -> Range<usize> {
        let model = crate::compile("main.dim", text).model.expect("teks valid");
        let node = model.nodes.iter().find(|n| n.id == id).expect("elemen ada");
        offset_at(text, node.span.line, node.span.col)..offset_at(text, node.span.end_line, node.span.end_col)
    }

    fn ids(text: &str) -> Vec<String> {
        let out = crate::compile("main.dim", text);
        assert!(!out.has_errors(), "{}\n{text}", out.render_diagnostics());
        out.model.unwrap().nodes.into_iter().map(|n| n.id).collect()
    }

    #[test]
    fn ids_come_from_names() {
        assert_eq!(id_from_name("Web App"), "web_app");
        assert_eq!(id_from_name("  API (v2)! "), "api_v2");
        assert_eq!(id_from_name("3D"), "e3d");
        assert_eq!(id_from_name("…"), "elemen");
        assert_eq!(unique_id("web", &["api"]), "web");
        assert_eq!(unique_id("web", &["web", "web_2"]), "web_3");
    }

    #[test]
    fn offsets_count_columns_per_character() {
        let text = "é a\nbc";
        assert_eq!(offset_at(text, 1, 1), 0);
        assert_eq!(offset_at(text, 1, 2), 2);
        assert_eq!(offset_at(text, 2, 2), 6);
        assert_eq!(offset_at(text, 9, 9), text.len());
    }

    #[test]
    fn child_goes_inside_an_existing_block() {
        let text = "system toko \"Toko\" {\n  container web \"Web\";\n}\n";
        let out = add_child(text, span_of(text, "toko"), "container", "api", "API").unwrap();
        assert_eq!(
            out,
            "system toko \"Toko\" {\n  container web \"Web\";\n  container api \"API\";\n}\n"
        );
        assert_eq!(ids(&out), ["toko", "toko.web", "toko.api"]);
    }

    #[test]
    fn child_opens_a_block_on_a_leaf_and_keeps_indentation() {
        let text = "system toko \"Toko\" {\n  container web \"Web\";\n}\nperson p \"P\";\n";
        let out = add_child(
            text,
            span_of(text, "toko.web"),
            "component",
            "keranjang",
            "Keranjang \"baru\"",
        )
        .unwrap();
        assert_eq!(
            out,
            "system toko \"Toko\" {\n  container web \"Web\" {\n    component keranjang \"Keranjang \\\"baru\\\"\";\n  }\n}\nperson p \"P\";\n"
        );
        assert_eq!(ids(&out), ["toko", "toko.web", "toko.web.keranjang", "p"]);
    }

    #[test]
    fn child_in_a_one_line_block() {
        let text = "system toko \"Toko\" { container web \"Web\"; }\n";
        let out = add_child(text, span_of(text, "toko"), "container", "api", "API").unwrap();
        assert_eq!(ids(&out), ["toko", "toko.web", "toko.api"]);
    }

    #[test]
    fn top_level_elements_and_relations_are_appended() {
        let text = "system toko \"Toko\" {\n  container web \"Web\";\n}";
        let out = add_top_level(text, "person", "pembeli", "Pembeli");
        let out = add_relation(&out, "pembeli", "toko.web", " belanja ");
        assert!(out.ends_with("}\nperson pembeli \"Pembeli\";\npembeli -> toko.web \"belanja\";\n"));
        let model = crate::compile("main.dim", &out).model.expect("valid");
        assert_eq!(model.edges.len(), 1);
        assert!(add_relation("", "a", "b", "").starts_with("a -> b;"));
    }

    #[test]
    fn imports_are_added_after_the_last_one() {
        let text = "// kepala\nimport \"shop.dim\";\nperson p \"P\";\n";
        assert_eq!(
            add_import("main.dim", text, "parts/api.dim").unwrap(),
            "// kepala\nimport \"shop.dim\";\nimport \"parts/api.dim\";\nperson p \"P\";\n"
        );
        assert_eq!(add_import("main.dim", text, "shop.dim"), None);
        assert_eq!(
            add_import("main.dim", "person p \"P\";", "a.dim").unwrap(),
            "import \"a.dim\";\n\nperson p \"P\";"
        );
        assert_eq!(
            add_import("main.dim", "dim \"0.5\"; amends \"base.dim\" // base", "a.dim").unwrap(),
            "dim \"0.5\"; amends \"base.dim\"; // base\nimport \"a.dim\";\n"
        );
        assert_eq!(
            add_import(
                "main.dim",
                "// head\ndim \"0.5\";amends \"base.dim\";person p;",
                "a.dim"
            )
            .unwrap(),
            "// head\ndim \"0.5\";amends \"base.dim\";\nimport \"a.dim\";\nperson p;"
        );
    }

    #[test]
    fn imports_follow_a_rename_and_a_delete() {
        let text = "import \"shop.dim\";\nimport \"payment.dim\"; // bayar\n";
        assert_eq!(
            retarget_imports("main.dim", text, "shop.dim", "parts/toko.dim").unwrap(),
            "import \"parts/toko.dim\";\nimport \"payment.dim\"; // bayar\n"
        );
        assert_eq!(retarget_imports("main.dim", text, "lain.dim", "x.dim"), None);
        // Dari file di subfolder, path-nya relatif terhadap folder file itu.
        assert_eq!(
            retarget_imports("parts/api.dim", "import \"../shop.dim\";", "shop.dim", "parts/toko.dim").unwrap(),
            "import \"toko.dim\";\n"
        );
        assert_eq!(
            rebase_imports("api.dim", "parts/api.dim", "import \"shop.dim\";").unwrap(),
            "import \"../shop.dim\";\n"
        );
        assert_eq!(rebase_imports("api.dim", "server.dim", "import \"shop.dim\";"), None);
        assert_eq!(
            drop_imports("main.dim", text, "shop.dim").unwrap(),
            "import \"payment.dim\"; // bayar\n"
        );
        assert_eq!(
            drop_imports("main.dim", text, "payment.dim").unwrap(),
            "import \"shop.dim\";\n // bayar\n"
        );
        assert_eq!(
            drop_plain_imports("main.dim", "amends \"shop.dim\";\nimport \"shop.dim\";\n", "shop.dim").unwrap(),
            "amends \"shop.dim\";\n"
        );
    }

    #[test]
    fn statements_are_removed_with_their_line() {
        let text = "system toko \"Toko\" {\n  container web \"Web\";\n  container api \"API\";\n}\n";
        let span = span_of(text, "toko.web");
        let out = apply(text, vec![(statement_extent(text, span), String::new())], &mut []);
        assert_eq!(out, "system toko \"Toko\" {\n  container api \"API\";\n}\n");
        // Di baris yang juga berisi statement lain, hanya statement itu yang dibuang.
        let text = "system toko \"Toko\" { container web \"Web\"; container api; }\n";
        let span = span_of(text, "toko.web");
        let out = apply(text, vec![(statement_extent(text, span), String::new())], &mut []);
        assert_eq!(ids(&out), ["toko", "toko.api"]);
    }

    #[test]
    fn relation_and_element_parts() {
        let text = "x: a.b -> ::c.d \"Label\" { op call }";
        let parts = relation_parts(text, 0..text.len()).unwrap();
        assert_eq!(parts.from.text, "a.b");
        assert_eq!(&text[parts.from.range.clone()], "a.b");
        assert_eq!(parts.to.text, "c.d");
        assert_eq!(&text[parts.to.range.clone()], "::c.d");
        assert_eq!(&text[parts.label.unwrap()], "\"Label\"");
        let text = "a -> b;";
        let parts = relation_parts(text, 0..text.len()).unwrap();
        assert_eq!(parts.label, None);
        let change = set_string(text, None, parts.to.range.end, "baca").unwrap();
        assert_eq!(apply(text, vec![change], &mut []), "a -> b \"baca\";");
        let text = "a -> b \"lama\";";
        let parts = relation_parts(text, 0..text.len()).unwrap();
        let change = set_string(text, parts.label, parts.to.range.end, "").unwrap();
        assert_eq!(apply(text, vec![change], &mut []), "a -> b;");

        let text = "container web;";
        let (id, name) = element_parts(text, 0..text.len()).unwrap();
        assert_eq!((&text[id.clone()], name), ("web", None));
        let change = set_string(text, None, id.end, "Web \"App\"").unwrap();
        assert_eq!(apply(text, vec![change], &mut []), "container web \"Web \\\"App\\\"\";");
    }

    #[test]
    fn steps_and_extends_are_found() {
        let text = "flow f \"F\" {\n  step a;\n  step b \"dua\";\n  step c\n}\nextend toko.web { tech \"X\" }\n";
        let steps = steps_to(text, 0..text.find("}\n").unwrap() + 1, &["b", "c"]);
        let out = apply(text, steps.into_iter().map(|r| (r, String::new())).collect(), &mut []);
        assert!(out.starts_with("flow f \"F\" {\n  step a;\n}\n"), "{out}");
        let found = extends(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].1.text, "toko.web");
        assert!(text[found[0].0.clone()].ends_with('}'));
    }

    #[test]
    fn edits_shift_tracked_ranges_and_carry_over_unrelated_typing() {
        let mut tracked = [Range { start: 6, end: 9 }];
        let out = apply("aa bb ccc", vec![(0..2, "xxxx".into())], &mut tracked);
        assert_eq!(&out[tracked[0].clone()], "ccc");
        assert_eq!(difference("abcdef", "abXYef"), (2..4, "XY".into()));
        assert_eq!(difference("aaa", "aaaa"), (3..3, "a".into()));
        // Teks valid tiga baris; yang diketik mengubah baris kedua dan menambah blok rusak di akhir.
        let old = "a;\nb;\nc;\n";
        let new = "a;\nb (rusak;\nc;\nsystem x {\n";
        assert_eq!(carry(old, new, 0..2), Some(0..2));
        assert_eq!(carry(old, new, 6..7), Some(13..14));
        assert_eq!(carry(old, new, 3..5), None, "baris yang sedang diedit");
        // Menambah di akhir file: sebelum ketikan yang rusak, bukan di dalam bloknya.
        assert_eq!(carry(old, new, 9..9), Some(16..16));
        // Menghapus seluruh baris pertama, sampai awal baris yang sedang diedit.
        assert_eq!(carry(old, new, 0..3), Some(0..3));
        assert_eq!(outermost(vec![5..9, 0..10, 12..14]), [0..10, 12..14]);
    }

    #[test]
    fn a_moved_block_is_reindented() {
        let text = "system a \"A\" {\n  container x \"X\";\n}\n";
        let statement = "component c \"C\" {\n      code f \"f()\";\n    }";
        let out = insert_child(text, span_of(text, "a.x"), statement, "    ").unwrap();
        assert_eq!(
            out,
            "system a \"A\" {\n  container x \"X\" {\n    component c \"C\" {\n      code f \"f()\";\n    }\n  }\n}\n"
        );
        assert_eq!(ids(&out), ["a", "a.x", "a.x.c", "a.x.c.f"]);
    }
}
