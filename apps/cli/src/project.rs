use dim::model::Model;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn read(path: &Path) -> Result<String, ExitCode> {
    fs::read_to_string(path).map_err(|e| {
        eprintln!("error: can't read `{}`: {e}", path.display());
        ExitCode::from(2)
    })
}

/// Compile proyek dengan file utama `path`. Nama di diagnostik dan `span.file` relatif terhadap folder file
/// utama. `Err` berisi exit code kalau file tidak terbaca atau model punya error.
pub fn compile(path: &str) -> Result<(Model, PathBuf, Vec<dim::Reference>), ExitCode> {
    let (out, folder) = compile_output(path)?;
    compiled(out, folder)
}

pub fn compile_output(path: &str) -> Result<(dim::Output, PathBuf), ExitCode> {
    let entry = Path::new(path);
    let text = read(entry)?;
    let name = entry.file_name().and_then(|n| n.to_str()).unwrap_or(path);
    let folder = entry.parent().map(Path::to_path_buf).unwrap_or_default();
    let out = dim::compile_with(name, &text, &dim::load::FsLoader { root: folder.clone() });
    Ok((out, folder))
}

pub fn compiled(out: dim::Output, folder: PathBuf) -> Result<(Model, PathBuf, Vec<dim::Reference>), ExitCode> {
    if !out.diagnostics.is_empty() {
        eprintln!("{}", out.render_diagnostics());
    }
    match out.model {
        Some(model) => Ok((model, folder, out.references)),
        None => {
            let n = out.diagnostics.iter().filter(|d| d.is_error()).count();
            Err(crate::failed(n))
        }
    }
}

/// `dim.config` awal: satu style untuk setiap role container.
fn starter_config() -> String {
    const STYLES: &str = "\
style role app { icon browser; background blue; }
style role service { icon server; background accent; }
style role database { icon database; background neutral; }
style role queue { icon queue; background purple; }
style role storage { icon storage; background orange; }
style role cache { icon cache; background teal; }
";
    dim::format::format(&format!("dim \"{}\";\n\n{STYLES}", dim::model::VERSION)).expect("valid starter styles")
}

pub fn init(folder: &Path) -> ExitCode {
    let target = folder.join(dim::load::CONFIG_FILE);
    let created =
        fs::create_dir_all(folder).and_then(|()| File::create_new(&target)?.write_all(starter_config().as_bytes()));
    match created {
        Ok(()) => {
            eprintln!("created: {}", target.display());
            let main = folder.join("main.dim");
            match File::create_new(&main).and_then(|mut f| f.write_all(include_bytes!("starter.dim"))) {
                Ok(()) => eprintln!("created: {}", main.display()),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => {
                    eprintln!("error: can't write `{}`: {e}", main.display());
                    return ExitCode::from(2);
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
            eprintln!("error: `{}` already exists", target.display());
            ExitCode::from(1)
        }
        Err(e) => {
            eprintln!("error: can't write `{}`: {e}", target.display());
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_config_is_canonical_and_valid() {
        let config = starter_config();
        assert_eq!(dim::format::format(&config).unwrap(), config);
        let main = format!(
            "dim \"{}\";\n\nperson buyer \"Buyer\" {{ description \"Pembeli.\"; }}\n",
            dim::model::VERSION
        );
        let loader = dim::load::MemLoader::new([(dim::load::CONFIG_FILE, config)]);
        let out = dim::compile_with("main.dim", &main, &loader);
        assert!(out.model.is_some(), "{}", out.render_diagnostics());
        assert_eq!(out.model.unwrap().config.styles.len(), 6);
    }
}
