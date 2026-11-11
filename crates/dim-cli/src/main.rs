use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
dim — parser bahasa diagram dim v0.1

Pemakaian:
  dim parse <file.dim> [--compact]   cetak model JSON ke stdout
  dim check <file.dim>               validasi saja, tanpa output JSON

Diagnostik ditulis ke stderr. Exit code: 0 sukses, 1 ada error, 2 salah pemakaian / file tidak terbaca.";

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
    let name = Path::new(path)
        .file_name()
        .map_or(path.as_str(), |n| n.to_str().unwrap_or(path));
    let out = dim::compile(name, &text);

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
    } else {
        eprintln!("ok: {} elemen, {} relasi", model.nodes.len(), model.edges.len());
    }
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}
