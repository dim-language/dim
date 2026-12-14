use crate::{args::Mode, project::read};
use std::fs::{self, File};
use std::io;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

pub fn run(paths: &[PathBuf], mode: Mode, out: &mut impl Write) -> io::Result<ExitCode> {
    if mode == Mode::Print {
        return match format_file(&paths[0]) {
            Ok(Some((_, formatted))) => {
                out.write_all(formatted.as_bytes())?;
                Ok(ExitCode::SUCCESS)
            }
            Ok(None) => Ok(ExitCode::from(1)),
            Err(code) => Ok(code),
        };
    }
    Ok(format_many(paths, mode))
}

fn format_many(paths: &[PathBuf], mode: Mode) -> ExitCode {
    let mut files = Vec::new();
    for path in paths {
        if let Err(e) = collect(path, &mut files) {
            eprintln!("error: can't read `{}`: {e}", path.display());
            return ExitCode::from(2);
        }
    }
    let mut failed = false;
    for file in &files {
        let (source, formatted) = match format_file(file) {
            Ok(Some(pair)) => pair,
            Ok(None) => {
                failed = true;
                continue;
            }
            Err(code) => return code,
        };
        if source == formatted {
            continue;
        }
        if mode == Mode::Check {
            eprintln!("`{}` needs formatting", file.display());
            failed = true;
        } else if let Err(e) = write_canonical(file, &source, &formatted) {
            eprintln!("error: can't write `{}`: {e}", file.display());
            return ExitCode::from(2);
        }
    }
    if failed { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

/// File `.dim` dan `dim.config` di `path`, urut per nama. Folder tersembunyi dilewati.
fn collect(path: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    if !path.is_dir() {
        fs::metadata(path)?;
        out.push(path.to_path_buf());
        return Ok(());
    }
    let mut entries = Vec::new();
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().unwrap_or_default();
        if name.starts_with('.') {
            continue;
        }
        let kind = entry.file_type()?;
        let directory = kind.is_dir();
        if directory
            || ((name.ends_with(".dim") || name == dim::load::CONFIG_FILE)
                && (!kind.is_symlink() || !entry.path().is_dir()))
        {
            entries.push((entry.path(), directory));
        }
    }
    entries.sort_unstable();
    for (entry, directory) in entries {
        if directory {
            collect(&entry, out)?;
        } else {
            out.push(entry);
        }
    }
    Ok(())
}

/// Isi file dan bentuk kanoniknya, atau `None` kalau ada error sintaks (sudah dicetak). `Err` kalau file tidak
/// terbaca.
fn format_file(path: &Path) -> Result<Option<(String, String)>, ExitCode> {
    let source = read(path)?;
    match dim::format::format(&source) {
        Ok(formatted) => Ok(Some((source, formatted))),
        Err(diagnostics) => {
            let file = dim::diag::SourceFile::new(path.display().to_string(), source);
            for diagnostic in diagnostics {
                eprint!("{}", dim::diag::render(&diagnostic, &file));
            }
            Ok(None)
        }
    }
}

fn write_canonical(path: &Path, original: &str, formatted: &str) -> io::Result<()> {
    let target = path.canonicalize()?;
    let mode = target.metadata()?.permissions();
    let directory = target.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let (temp, mut file) = (0..)
        .find_map(|n| {
            let temp = directory.join(format!(".dim-fmt-{}-{n}", std::process::id()));
            match File::create_new(&temp) {
                Ok(file) => Some(Ok((temp, file))),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => None,
                Err(e) => Some(Err(e)),
            }
        })
        .expect("temporary file sequence is unbounded")?;
    let result = (|| {
        file.write_all(formatted.as_bytes())?;
        file.set_permissions(mode)?;
        file.sync_all()?;
        drop(file);
        if fs::read_to_string(&target)? != original {
            return Err(io::Error::other("the file changed while it was being formatted"));
        }
        fs::rename(&temp, target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
