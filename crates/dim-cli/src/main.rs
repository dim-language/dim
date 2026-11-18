use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
dim: parser bahasa diagram dim v0.4

Pemakaian:
  dim parse <file.dim> [--compact]   cetak model JSON ke stdout
  dim check <file.dim>               validasi saja, tanpa output JSON

File yang di-`import` atau di-`amends` dibaca relatif terhadap file yang menulisnya.

Diagnostik ditulis ke stderr. Exit code: 0 sukses, 1 ada error (termasuk pelanggaran rule;
`parse` tetap mencetak JSON kalau modelnya valid), 2 salah pemakaian / file tidak terbaca.";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, rest) = match args.split_first() {
        Some((cmd, rest)) => (cmd.as_str(), rest),
        None => return usage(),
    };
    let compact = rest.iter().any(|a| a == "--compact");
    let files: Vec<&String> = rest.iter().filter(|a| !a.starts_with("--")).collect();
    let emit_json = match cmd {
        "parse" => true,
        "check" => false,
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        _ => return usage(),
    };
    let [path] = files.as_slice() else { return usage() };

    let text = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("error: tidak bisa membaca `{path}`: {e}");
            return ExitCode::from(2);
        }
    };
    // Nama di diagnostik dan `span.file` relatif terhadap folder file utama.
    let entry = Path::new(path.as_str());
    let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or(path);
    let root = entry.parent().map(Path::to_path_buf).unwrap_or_default();
    let out = dim::compile_with(name, &text, &dim::load::FsLoader { root });

    if !out.diagnostics.is_empty() {
        eprintln!("{}", out.render_diagnostics());
    }
    let Some(model) = out.model else {
        let n = out.diagnostics.iter().filter(|d| d.is_error()).count();
        eprintln!("gagal: {n} error");
        return ExitCode::from(1);
    };
    if emit_json {
        let json = if compact {
            serde_json::to_string(&model)
        } else {
            serde_json::to_string_pretty(&model)
        };
        println!("{}", json.expect("model selalu bisa diserialisasi"));
    }
    // Model tetap dibuat walau ada pelanggaran rule; exit code tetap menandai error.
    let violations = out.diagnostics.iter().filter(|d| d.is_error()).count();
    if violations > 0 {
        eprintln!("gagal: {violations} pelanggaran rule");
        return ExitCode::from(1);
    }
    if !emit_json {
        eprintln!(
            "ok: {} file, {} elemen, {} relasi, {} flow",
            out.files.len(),
            model.nodes.len(),
            model.edges.len(),
            model.flows.len()
        );
    }
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
